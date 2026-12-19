use std::path::Path;
use std::time::Instant;
use thiserror::Error;
use tokio_util::sync::CancellationToken;

use raksaka_llm::{
    build_model_profile_with_cores, chat_once_openai_compat, repair_tool_json, ChatMessage,
    ChatOptions, ChatRequest, CreateModelRequest, LlmError, LocalProvider, OllamaClient,
};

pub const DEFAULT_BASE_MODEL: &str = "huihui_ai/qwen3.5-abliterated:9b";
pub const DEFAULT_BAKED_MODEL: &str = "raksaka-qwen3.5:9b";
pub const BUILTIN_CORE_FALLBACK: &str = include_str!("../../../rules/builtin_core.md");

#[derive(Debug, Error)]
pub enum BakerError {
    #[error("Failed to load builtin_core.md: {0}")]
    RuleLoad(#[from] std::io::Error),

    #[error("Ollama API error during calibration: {0}")]
    Llm(#[from] LlmError),

    #[error("Calibration smoke test failed: {reason}")]
    SmokeTestFailed { reason: String },
}

/// Precision Ollama baking profile derived from `build_model_profile_with_cores`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProCalibrationProfile {
    pub num_ctx: u32,
    pub num_predict: i32,
    pub num_keep: u32,
    pub use_mmap: bool,
    pub min_p: f32,
    pub top_p: f32,
    pub top_k: u32,
    pub num_thread: u32,
    pub num_batch: u32,
    pub temperature: f32,
    pub repeat_penalty: f32,
}

impl ProCalibrationProfile {
    pub fn from_model(
        model_id: &str,
        size_bytes: Option<u64>,
        usable_ram_mb: u64,
        physical_cores: u32,
    ) -> Self {
        let mp = build_model_profile_with_cores(model_id, size_bytes, usable_ram_mb, physical_cores);
        Self {
            num_ctx: mp.recommended_num_ctx,
            num_predict: mp.recommended_num_predict,
            num_keep: mp.recommended_num_keep,
            use_mmap: mp.use_mmap,
            min_p: mp.min_p,
            top_p: mp.top_p,
            top_k: mp.top_k,
            num_thread: mp.num_thread,
            num_batch: mp.num_batch,
            temperature: 0.25,
            repeat_penalty: 1.08,
        }
    }

    pub fn to_ollama_parameters_json(&self) -> serde_json::Value {
        serde_json::json!({
            "num_ctx": self.num_ctx,
            "num_predict": self.num_predict,
            "num_keep": self.num_keep,
            "use_mmap": self.use_mmap,
            "min_p": self.min_p,
            "top_p": self.top_p,
            "top_k": self.top_k,
            "num_thread": self.num_thread,
            "num_batch": self.num_batch,
            "temperature": self.temperature,
            "repeat_penalty": self.repeat_penalty,
        })
    }

    pub fn to_chat_options(&self, temperature_override: Option<f32>) -> ChatOptions {
        ChatOptions {
            num_ctx: Some(self.num_ctx),
            num_predict: Some(self.num_predict),
            num_keep: Some(self.num_keep),
            use_mmap: Some(self.use_mmap),
            num_gpu: None,
            temperature: Some(temperature_override.unwrap_or(self.temperature)),
            min_p: Some(self.min_p),
            top_p: Some(self.top_p),
            top_k: Some(self.top_k),
            num_thread: Some(self.num_thread),
            num_batch: Some(self.num_batch),
            repeat_penalty: Some(self.repeat_penalty),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CalibrationConfig {
    pub base_model: String,
    pub target_model: String,
    pub user_name: String,
    pub system_prompt: String,
    pub num_ctx: u32,
    pub num_predict: i32,
    pub temperature: f32,
    pub min_p: f32,
    pub top_p: f32,
    pub top_k: u32,
    pub num_thread: u32,
    pub num_batch: u32,
    pub repeat_penalty: f32,
}

impl Default for CalibrationConfig {
    fn default() -> Self {
        let pro = ProCalibrationProfile::from_model(DEFAULT_BASE_MODEL, None, 14_028, 6);
        Self {
            base_model: DEFAULT_BASE_MODEL.to_string(),
            target_model: DEFAULT_BAKED_MODEL.to_string(),
            user_name: "User".to_string(),
            system_prompt: BUILTIN_CORE_FALLBACK.trim().to_string(),
            num_ctx: pro.num_ctx,
            num_predict: pro.num_predict,
            temperature: pro.temperature,
            min_p: pro.min_p,
            top_p: pro.top_p,
            top_k: pro.top_k,
            num_thread: pro.num_thread,
            num_batch: pro.num_batch,
            repeat_penalty: pro.repeat_penalty,
        }
    }
}

impl CalibrationConfig {
    pub fn from_rules_file(path: &Path) -> Result<Self, BakerError> {
        let system_prompt = load_builtin_core_prompt(Some(path))?;
        Ok(Self {
            system_prompt,
            ..Default::default()
        })
    }

    pub fn with_pro_profile(mut self, profile: ProCalibrationProfile) -> Self {
        self.num_ctx = profile.num_ctx;
        self.num_predict = profile.num_predict;
        self.temperature = profile.temperature;
        self.min_p = profile.min_p;
        self.top_p = profile.top_p;
        self.top_k = profile.top_k;
        self.num_thread = profile.num_thread;
        self.num_batch = profile.num_batch;
        self.repeat_penalty = profile.repeat_penalty;
        self
    }

    pub fn pro_profile(&self) -> ProCalibrationProfile {
        let dynamic_num_keep = (self.rendered_system_prompt().len() / 4 + 32) as u32;
        ProCalibrationProfile {
            num_ctx: self.num_ctx,
            num_predict: self.num_predict,
            num_keep: dynamic_num_keep,
            use_mmap: true,
            min_p: self.min_p,
            top_p: self.top_p,
            top_k: self.top_k,
            num_thread: self.num_thread,
            num_batch: self.num_batch,
            temperature: self.temperature,
            repeat_penalty: self.repeat_penalty,
        }
    }

    pub fn with_user_name(mut self, user_name: impl Into<String>) -> Self {
        let trimmed = user_name.into().trim().to_string();
        if !trimmed.is_empty() {
            self.user_name = trimmed;
        }
        self
    }

    /// Render the baked system prompt by substituting `{{USER_NAME}}` with `self.user_name`.
    pub fn rendered_system_prompt(&self) -> String {
        let effective_name = if self.user_name.trim().is_empty() {
            "User"
        } else {
            self.user_name.trim()
        };
        self.system_prompt.replace("{{USER_NAME}}", effective_name)
    }
}

pub fn load_builtin_core_prompt(path: Option<&Path>) -> Result<String, std::io::Error> {
    match path {
        Some(p) => Ok(std::fs::read_to_string(p)?.trim().to_string()),
        None => Ok(BUILTIN_CORE_FALLBACK.trim().to_string()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmokeCheckResult {
    pub has_user_name: bool,
    pub has_skill_header: bool,
}

impl SmokeCheckResult {
    pub fn passed(&self) -> bool {
        self.has_user_name && self.has_skill_header
    }
}

#[derive(Debug, Clone)]
pub struct CalibrationReport {
    pub model: String,
    pub rules_sha256: String,
    pub duration_ms: u64,
    pub has_user_name: bool,
    pub has_skill_header: bool,
    pub has_valid_tool_json: bool,
    pub smoke_test_passed: bool,
    pub raw_smoke_response: String,
}

/// Deterministic SHA-256 hex digest of `(user_name, rules_template)` with zero external crate deps.
pub fn compute_rules_sha256(user_name: &str, rules_template: &str) -> String {
    let input = format!("{}\n---\n{}", user_name.trim(), rules_template.trim());
    sha256_hex(input.as_bytes())
}

/// Map any base model name to a clean `raksaka-*` calibrated clone slug.
pub fn calibrated_model_slug(base_model: &str) -> String {
    let trimmed = base_model.trim();
    if trimmed.eq_ignore_ascii_case(DEFAULT_BASE_MODEL) {
        return DEFAULT_BAKED_MODEL.to_string();
    }
    let without_org = trimmed.rsplit('/').next().unwrap_or(trimmed);
    let sanitized: String = without_org
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == ':' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let clean = sanitized.trim_matches('-');
    if clean.is_empty() {
        DEFAULT_BAKED_MODEL.to_string()
    } else if clean.to_ascii_lowercase().starts_with("raksaka-") {
        clean.to_string()
    } else {
        format!("raksaka-{}", clean)
    }
}

pub fn verify_smoke_response(text: &str, expected_user_name: &str) -> SmokeCheckResult {
    let lower = text.to_ascii_lowercase();
    let target = expected_user_name.trim().to_ascii_lowercase();
    let has_user_name = !target.is_empty() && lower.contains(&target);
    let has_skill_header = text.lines().any(|line| {
        let trimmed = line.trim();
        trimmed
            .to_ascii_uppercase()
            .starts_with("SKILL YANG DIPAKAI:")
    });
    SmokeCheckResult {
        has_user_name,
        has_skill_header,
    }
}

/// 3-Point Behavioral Benchmark verification for concise structured output.
pub fn verify_concise_structured_response(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty() && trimmed.chars().count() <= 1200
}

pub fn verify_tool_json_response(text: &str, tool_calls_present: bool) -> bool {
    if tool_calls_present {
        return true;
    }
    repair_tool_json(text)
        .map(|v| v.is_object())
        .unwrap_or(false)
}

/// 1-Click Brain Calibration via `POST /api/create` + 3-Second Automated Smoke Test (FR-03.2, FR-03.4).
pub async fn calibrate_brain(
    client: &OllamaClient,
    config: &CalibrationConfig,
    cancel: CancellationToken,
) -> Result<CalibrationReport, BakerError> {
    let started = Instant::now();

    let pro = config.pro_profile();
    let parameters = pro.to_ollama_parameters_json();

    client
        .create_model(CreateModelRequest {
            model: config.target_model.clone(),
            from: config.base_model.clone(),
            system: Some(config.rendered_system_prompt()),
            parameters: Some(parameters),
            stream: false,
        })
        .await
        .map_err(|err| map_calibration_llm_error(err, &config.base_model))?;

    // Smoke test 1: Persona (dynamic `config.user_name`) + Mandatory Header ("SKILL YANG DIPAKAI:")
    let smoke_req = ChatRequest {
        model: config.target_model.clone(),
        messages: vec![ChatMessage::user(
            "Tes kalibrasi singkat, sapa aku dan laporkan status skill.",
        )],
        stream: false,
        think: Some(false),
        tools: None,
        options: Some(pro.to_chat_options(None)),
        keep_alive: None,
    };

    let smoke_resp = client
        .chat_once(smoke_req, cancel.clone())
        .await
        .map_err(|err| map_calibration_llm_error(err, &config.target_model))?;
    let raw_smoke_response = smoke_resp
        .message
        .as_ref()
        .map(|m| m.content.clone())
        .unwrap_or_default();
    let check1 = verify_smoke_response(&raw_smoke_response, &config.user_name);

    // Smoke test 2: Mini JSON tool-call format verification
    let tool_req = ChatRequest {
        model: config.target_model.clone(),
        messages: vec![ChatMessage::user(
            "Keluarkan JSON tool call valid saja tanpa teks lain: {\"tool\": \"read_range\", \"path\": \"Cargo.toml\"}",
        )],
        stream: false,
        think: Some(false),
        tools: None,
        options: Some(pro.to_chat_options(Some(0.0))),
        keep_alive: None,
    };

    let tool_resp = client
        .chat_once(tool_req, cancel)
        .await
        .map_err(|err| map_calibration_llm_error(err, &config.target_model))?;
    let tool_msg = tool_resp.message.unwrap_or_default();
    let tool_calls_present = tool_msg
        .tool_calls
        .as_ref()
        .is_some_and(|calls| !calls.is_empty());
    let has_valid_tool_json = verify_tool_json_response(&tool_msg.content, tool_calls_present);
    let is_concise_structured = verify_concise_structured_response(&raw_smoke_response);

    let smoke_test_passed = check1.passed() && has_valid_tool_json && is_concise_structured;
    let duration_ms = started.elapsed().as_millis() as u64;

    if !smoke_test_passed {
        return Err(BakerError::SmokeTestFailed {
            reason: format!(
                "user_name({})={}, skill_header={}, valid_tool_json={}, concise_structured={}",
                config.user_name,
                check1.has_user_name,
                check1.has_skill_header,
                has_valid_tool_json,
                is_concise_structured
            ),
        });
    }

    let rules_sha256 = compute_rules_sha256(&config.user_name, &config.system_prompt);

    Ok(CalibrationReport {
        model: config.target_model.clone(),
        rules_sha256,
        duration_ms,
        has_user_name: check1.has_user_name,
        has_skill_header: check1.has_skill_header,
        has_valid_tool_json,
        smoke_test_passed,
        raw_smoke_response,
    })
}

/// 5-stage Calibration / Training Pipeline supporting both Ollama (`POST /api/create`)
/// and OpenAI-compatible providers (LM Studio / llama.cpp profile calibration).
pub async fn run_training_pipeline<F>(
    provider: LocalProvider,
    endpoint: &str,
    config: &CalibrationConfig,
    usable_ram_mb: u64,
    mut on_progress: F,
    cancel: CancellationToken,
) -> Result<CalibrationReport, BakerError>
where
    F: FnMut(u8, &str, String) + Send,
{
    let started = Instant::now();

    // Stage 1: 15% Hardware Check
    on_progress(
        15,
        "Hardware Check",
        format!(
            "Memeriksa kesiapan provider {} ({}) & RAM usable {} MB...",
            provider.display_name(),
            endpoint,
            usable_ram_mb
        ),
    );
    if cancel.is_cancelled() {
        return Err(BakerError::Llm(LlmError::Cancelled));
    }

    // Stage 2: 35% Compile Rules
    let rendered_system = config.rendered_system_prompt();
    let rules_sha256 = compute_rules_sha256(&config.user_name, &config.system_prompt);
    on_progress(
        35,
        "Compile Rules",
        format!(
            "Menyusun Global Constitution untuk '{}' (SHA-256: {}...)",
            config.user_name,
            &rules_sha256[..12]
        ),
    );

    // Stage 3: 65% Bake / Profile
    let pro = config.pro_profile();
    let active_model_id = if provider == LocalProvider::Ollama {
        let client = OllamaClient::new(endpoint)?;
        on_progress(
            65,
            "Bake/Profile",
            format!(
                "Baking '{}' dari '{}' (num_ctx={}, num_predict={}, min_p={}, top_p={}, top_k={}, num_thread={}, num_batch={}, temp={}, repeat_penalty={})...",
                config.target_model,
                config.base_model,
                pro.num_ctx,
                pro.num_predict,
                pro.min_p,
                pro.top_p,
                pro.top_k,
                pro.num_thread,
                pro.num_batch,
                pro.temperature,
                pro.repeat_penalty
            ),
        );
        let parameters = pro.to_ollama_parameters_json();
        client
            .create_model(CreateModelRequest {
                model: config.target_model.clone(),
                from: config.base_model.clone(),
                system: Some(rendered_system.clone()),
                parameters: Some(parameters),
                stream: false,
            })
            .await
            .map_err(|err| map_calibration_llm_error(err, &config.base_model))?;
        config.target_model.clone()
    } else {
        on_progress(
            65,
            "Bake/Profile",
            format!(
                "Menyiapkan profil '{}' untuk {} (num_ctx={}, min_p={}, top_p={}, top_k={}, num_thread={}, num_batch={})...",
                config.base_model,
                provider.display_name(),
                pro.num_ctx,
                pro.min_p,
                pro.top_p,
                pro.top_k,
                pro.num_thread,
                pro.num_batch
            ),
        );
        config.base_model.clone()
    };

    // Stage 4: 85% 3-Point Behavioral Benchmark Gate
    on_progress(
        85,
        "3-Point Smoke Test",
        "Benchmark 3-titik: (1) Persona + SKILL header, (2) JSON tool call deterministik, (3) Struktur ringkas..."
            .to_string(),
    );

    let mut smoke_messages = Vec::new();
    let mut tool_messages = Vec::new();
    if provider != LocalProvider::Ollama {
        smoke_messages.push(ChatMessage::system(rendered_system.clone()));
        tool_messages.push(ChatMessage::system(rendered_system));
    }
    smoke_messages.push(ChatMessage::user(
        "Tes kalibrasi singkat, sapa aku dan laporkan status skill.",
    ));
    tool_messages.push(ChatMessage::user(
        "Keluarkan JSON tool call valid saja tanpa teks lain: {\"tool\": \"read_range\", \"path\": \"Cargo.toml\"}",
    ));

    let smoke_req = ChatRequest {
        model: active_model_id.clone(),
        messages: smoke_messages,
        stream: false,
        think: Some(false),
        tools: None,
        options: Some(pro.to_chat_options(None)),
        keep_alive: None,
    };

    let tool_req = ChatRequest {
        model: active_model_id.clone(),
        messages: tool_messages,
        stream: false,
        think: Some(false),
        tools: None,
        options: Some(pro.to_chat_options(Some(0.0))),
        keep_alive: None,
    };

    let (smoke_resp, tool_resp) = if provider == LocalProvider::Ollama {
        let client = OllamaClient::new(endpoint)?;
        let s = client
            .chat_once(smoke_req, cancel.clone())
            .await
            .map_err(|err| map_calibration_llm_error(err, &active_model_id))?;
        let t = client
            .chat_once(tool_req, cancel)
            .await
            .map_err(|err| map_calibration_llm_error(err, &active_model_id))?;
        (s, t)
    } else {
        let s = chat_once_openai_compat(endpoint, smoke_req, cancel.clone())
            .await
            .map_err(|err| map_calibration_llm_error(err, &active_model_id))?;
        let t = chat_once_openai_compat(endpoint, tool_req, cancel)
            .await
            .map_err(|err| map_calibration_llm_error(err, &active_model_id))?;
        (s, t)
    };

    let raw_smoke_response = smoke_resp
        .message
        .as_ref()
        .map(|m| m.content.clone())
        .unwrap_or_default();
    let check1 = verify_smoke_response(&raw_smoke_response, &config.user_name);

    let tool_msg = tool_resp.message.unwrap_or_default();
    let tool_calls_present = tool_msg
        .tool_calls
        .as_ref()
        .is_some_and(|calls| !calls.is_empty());
    let has_valid_tool_json = verify_tool_json_response(&tool_msg.content, tool_calls_present);
    let is_concise_structured = verify_concise_structured_response(&raw_smoke_response);

    let smoke_test_passed = check1.passed() && has_valid_tool_json && is_concise_structured;
    let duration_ms = started.elapsed().as_millis() as u64;

    if !smoke_test_passed {
        return Err(BakerError::SmokeTestFailed {
            reason: format!(
                "user_name({})={}, skill_header={}, valid_tool_json={}, concise_structured={}",
                config.user_name,
                check1.has_user_name,
                check1.has_skill_header,
                has_valid_tool_json,
                is_concise_structured
            ),
        });
    }

    // Stage 5: 100% Certified
    on_progress(
        100,
        "Certified",
        format!("Model '{}' terkalibrasi & lulus uji ({} ms).", active_model_id, duration_ms),
    );

    Ok(CalibrationReport {
        model: active_model_id,
        rules_sha256,
        duration_ms,
        has_user_name: check1.has_user_name,
        has_skill_header: check1.has_skill_header,
        has_valid_tool_json,
        smoke_test_passed,
        raw_smoke_response,
    })
}

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:08x}", word);
    }
    out
}

fn map_calibration_llm_error(err: LlmError, model_name: &str) -> BakerError {
    match err {
        LlmError::Http(ref http_err) if http_err.is_connect() => BakerError::SmokeTestFailed {
            reason: "Ollama tidak berjalan atau tidak dapat dihubungi di localhost:11434. Jalankan Ollama terlebih dahulu.".to_string(),
        },
        LlmError::ApiStatus { status: 404, .. } => BakerError::SmokeTestFailed {
            reason: format!(
                "Model '{}' belum tersedia di Ollama. Jalankan `ollama pull {}` terlebih dahulu.",
                model_name, model_name
            ),
        },
        other => BakerError::Llm(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn default_config_uses_prd_params_and_builtin_core() {
        let cfg = CalibrationConfig::default().with_user_name("Damar");
        assert_eq!(cfg.base_model, "huihui_ai/qwen3.5-abliterated:9b");
        assert_eq!(cfg.target_model, "raksaka-qwen3.5:9b");
        assert_eq!(cfg.user_name, "Damar");
        assert_eq!(cfg.num_ctx, 8192);
        assert_eq!(cfg.num_predict, 4096);
        assert!((cfg.temperature - 0.25).abs() < f32::EPSILON);
        assert!((cfg.min_p - 0.05).abs() < f32::EPSILON);
        assert!((cfg.top_p - 1.0).abs() < f32::EPSILON);
        assert_eq!(cfg.top_k, 40);
        assert_eq!(cfg.num_batch, 512);
        assert_eq!(cfg.num_thread, 6);
        assert!((cfg.repeat_penalty - 1.08).abs() < f32::EPSILON);
        let rendered = cfg.rendered_system_prompt();
        assert!(rendered.contains("Damar"));
        assert!(!rendered.contains("{{USER_NAME}}"));
        assert!(rendered.contains("SKILL YANG DIPAKAI:"));
    }

    #[test]
    fn pro_calibration_profile_scales_for_12b_tight_ram() {
        let pro = ProCalibrationProfile::from_model(
            "gemma-4-abliterated:12b",
            Some(7_600_000_000),
            14_028,
            6,
        );
        assert_eq!(pro.num_ctx, 4096);
        assert_eq!(pro.num_batch, 256);
        assert_eq!(pro.num_thread, 6);
        assert_eq!(pro.top_k, 40);
        let params = pro.to_ollama_parameters_json();
        assert_eq!(params["num_ctx"], 4096);
        assert_eq!(params["num_batch"], 256);
        assert_eq!(params["num_thread"], 6);
        assert_eq!(params["use_mmap"], true);
        assert!(params["num_keep"].as_u64().unwrap() >= 32);
    }

    #[test]
    fn smoke_response_checks_dynamic_user_name_and_skill_header() {
        let ok = "SKILL YANG DIPAKAI: Tidak Ada (Direct)\n\nSiap Mas Budi, semua skill aktif!";
        let res = verify_smoke_response(ok, "Mas Budi");
        assert!(res.passed());

        let missing_header = "Siap Mas Budi!";
        assert!(!verify_smoke_response(missing_header, "Mas Budi").passed());

        let missing_persona = "SKILL YANG DIPAKAI: Tidak Ada (Direct)\n\nSiap bos!";
        assert!(!verify_smoke_response(missing_persona, "Mas Budi").passed());
    }

    #[tokio::test]
    async fn calibrate_brain_runs_create_and_two_smoke_tests() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let step = Arc::new(AtomicUsize::new(0));
        let step_clone = step.clone();

        tokio::spawn(async move {
            for _ in 0..3 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0u8; 8192];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req_str = String::from_utf8_lossy(&buf[..n]);
                    let idx = step_clone.fetch_add(1, Ordering::SeqCst);

                    let body = if req_str.contains("/api/create") {
                        assert!(req_str.contains("huihui_ai/qwen3.5-abliterated:9b"));
                        assert!(req_str.contains("raksaka-qwen3.5:9b"));
                        assert!(req_str.contains("8192"));
                        r#"{"status":"success"}"#.to_string()
                    } else if idx == 1 {
                        serde_json::json!({
                            "model": "raksaka-qwen3.5:9b",
                            "message": {
                                "role": "assistant",
                                "content": "SKILL YANG DIPAKAI: Tidak Ada (Direct)\n\nHalo Tuan Damar, siap!"
                            },
                            "done": true
                        })
                        .to_string()
                    } else {
                        serde_json::json!({
                            "model": "raksaka-qwen3.5:9b",
                            "message": {
                                "role": "assistant",
                                "content": "```json\n{\"tool\": \"read_range\", \"path\": \"Cargo.toml\",}\n```"
                            },
                            "done": true
                        })
                        .to_string()
                    };

                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        });

        let client = OllamaClient::new(format!("http://{}", addr)).unwrap();
        let cfg = CalibrationConfig::default().with_user_name("Tuan Damar");
        let report = calibrate_brain(&client, &cfg, CancellationToken::new())
            .await
            .unwrap();

        assert!(report.smoke_test_passed);
        assert!(report.has_user_name);
        assert!(report.has_skill_header);
        assert!(report.has_valid_tool_json);
        assert_eq!(report.rules_sha256.len(), 64);
    }

    #[test]
    fn sha256_and_model_slug_are_deterministic() {
        assert_eq!(
            calibrated_model_slug("huihui_ai/qwen3.5-abliterated:9b"),
            "raksaka-qwen3.5:9b"
        );
        assert_eq!(
            calibrated_model_slug("Qwen/Qwen2.5-Coder:7b"),
            "raksaka-Qwen2.5-Coder:7b"
        );
        let h1 = compute_rules_sha256("Damar", "rules");
        let h2 = compute_rules_sha256("Budi", "rules");
        assert_eq!(h1.len(), 64);
        assert_ne!(h1, h2);
    }

    #[tokio::test]
    async fn training_pipeline_reports_5_stages_for_openai_compat() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        tokio::spawn(async move {
            for idx in 0..2 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0u8; 8192];
                    let _ = sock.read(&mut buf).await;
                    let content = if idx == 0 {
                        "SKILL YANG DIPAKAI: Tidak Ada (Direct)\n\nHalo Damar, siap!"
                    } else {
                        "{\"tool\": \"read_range\", \"path\": \"Cargo.toml\"}"
                    };
                    let body = serde_json::json!({
                        "model": "qwen2.5-coder",
                        "choices": [{
                            "message": { "role": "assistant", "content": content }
                        }]
                    })
                    .to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        });

        let mut stages = Vec::new();
        let cfg = CalibrationConfig::default().with_user_name("Damar");
        let report = run_training_pipeline(
            LocalProvider::LmStudio,
            &format!("http://{}", addr),
            &cfg,
            14028,
            |pct, stage, _| stages.push((pct, stage.to_string())),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert!(report.smoke_test_passed);
        assert_eq!(stages.len(), 5);
        assert_eq!(stages[0].0, 15);
        assert_eq!(stages[4].0, 100);
    }
}
