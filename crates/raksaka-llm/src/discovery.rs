use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::process::Command;
use std::time::Duration;
use tokio::join;

use crate::ollama_client::DEFAULT_OLLAMA_BASE_URL;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const PROBE_TIMEOUT_MS: u64 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LocalProvider {
    Ollama,
    LmStudio,
    LlamaCpp,
    Custom,
}

impl LocalProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::LmStudio => "lm_studio",
            Self::LlamaCpp => "llama_cpp",
            Self::Custom => "custom",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Ollama => "Ollama",
            Self::LmStudio => "LM Studio",
            Self::LlamaCpp => "llama.cpp",
            Self::Custom => "Custom OpenAI-Compat",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredModel {
    pub id: String,
    pub provider: LocalProvider,
    pub endpoint: String,
    pub size_bytes: Option<u64>,
    pub supports_vision: Option<bool>,
    pub family: Option<String>,
    pub quantization: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RamFitLevel {
    Optimal,
    Tight,
    RiskOom,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelTier {
    Micro,
    Mid,
    Heavy,
    Ultra,
}

impl ModelTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Micro => "Micro",
            Self::Mid => "Mid",
            Self::Heavy => "Heavy",
            Self::Ultra => "Ultra",
        }
    }
}

/// Infer model parameter tier (`Micro < 4.5B`, `Mid 4.5B–10.5B`, `Heavy 10.5B–20B`, `Ultra > 20B`).
pub fn infer_model_tier(model_id: &str, size_bytes: Option<u64>) -> ModelTier {
    let lower = model_id.to_ascii_lowercase();
    if let Some(bytes) = size_bytes {
        // Rough Q4_K_M mapping (~0.60–0.65 GB per B params)
        if bytes > 13_000_000_000 {
            return ModelTier::Ultra;
        } else if bytes >= 6_800_000_000 {
            return ModelTier::Heavy;
        } else if bytes >= 2_900_000_000 {
            return ModelTier::Mid;
        } else if bytes > 0 {
            return ModelTier::Micro;
        }
    }

    if lower.contains("32b") || lower.contains("30b") || lower.contains("27b") || lower.contains("70b") {
        ModelTier::Ultra
    } else if lower.contains("12b") || lower.contains("13b") || lower.contains("14b") || lower.contains("20b") {
        ModelTier::Heavy
    } else if lower.contains("7b") || lower.contains("8b") || lower.contains("9b") || lower.contains("10b") {
        ModelTier::Mid
    } else if lower.contains("0.5b")
        || lower.contains("1b")
        || lower.contains("1.5b")
        || lower.contains("2b")
        || lower.contains("3b")
        || lower.contains("4b")
    {
        ModelTier::Micro
    } else {
        ModelTier::Mid
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KvArchitecture {
    pub n_layers: u32,
    pub n_kv_heads: u32,
    pub head_dim: u32,
    pub max_model_ctx: u32,
}

/// Extract GQA KV-cache dimensions from Ollama `/api/show` `model_info`.
pub fn parse_kv_architecture(model_info: &serde_json::Value) -> Option<KvArchitecture> {
    let obj = model_info.as_object()?;
    let mut n_layers: Option<u32> = None;
    let mut n_kv_heads: Option<u32> = None;
    let mut n_heads: Option<u32> = None;
    let mut embedding_len: Option<u32> = None;
    let mut key_length: Option<u32> = None;
    let mut max_model_ctx: Option<u32> = None;

    for (k, v) in obj {
        let Some(num) = v.as_u64() else {
            continue;
        };
        let n = num as u32;
        if k.ends_with(".block_count") {
            n_layers = Some(n);
        } else if k.ends_with(".attention.head_count_kv") {
            n_kv_heads = Some(n);
        } else if k.ends_with(".attention.head_count") {
            n_heads = Some(n);
        } else if k.ends_with(".attention.key_length") {
            key_length = Some(n);
        } else if k.ends_with(".embedding_length") {
            embedding_len = Some(n);
        } else if k.ends_with(".context_length") {
            max_model_ctx = Some(n);
        }
    }

    let n_layers = n_layers?;
    let n_kv_heads = n_kv_heads.or(n_heads)?;
    let head_dim = key_length.or_else(|| {
        let emb = embedding_len?;
        let heads = n_heads?;
        emb.checked_div(heads)
    })?;

    if n_layers == 0 || n_kv_heads == 0 || head_dim == 0 {
        return None;
    }

    Some(KvArchitecture {
        n_layers,
        n_kv_heads,
        head_dim,
        max_model_ctx: max_model_ctx.unwrap_or(32_768),
    })
}

/// Exact KV-cache bytes per token: `2 * n_layers * n_kv_heads * head_dim * bytes_per_elem`.
/// - `q4_0`: 0.5 bytes/elem
/// - `q8_0`: 1.0 bytes/elem
/// - `f16` / default: 2.0 bytes/elem
pub fn exact_kv_bytes_per_token(arch: &KvArchitecture, kv_quant: &str) -> u64 {
    let base = 2u64
        .saturating_mul(u64::from(arch.n_layers))
        .saturating_mul(u64::from(arch.n_kv_heads))
        .saturating_mul(u64::from(arch.head_dim));
    match kv_quant.trim().to_ascii_lowercase().as_str() {
        "q4_0" | "q4_1" | "q4" => base / 2,
        "q8_0" | "q8" => base,
        _ => base.saturating_mul(2),
    }
}

/// Dynamically select the largest safe context window from `[32768, 16384, 8192, 6144, 4096, 2048]`
/// leaving at least `2048 MB` OS headroom.
pub fn compute_optimal_num_ctx(
    arch: Option<&KvArchitecture>,
    size_bytes: Option<u64>,
    avail_ram_mb: u64,
    kv_quant: &str,
) -> u32 {
    const OS_HEADROOM_MB: u64 = 2048;
    const CANDIDATES: &[u32] = &[32_768, 16_384, 8_192, 6_144, 4_096, 2_048];

    let model_mb = size_bytes.unwrap_or(0) / (1024 * 1024);
    let max_allowed = arch.map(|a| a.max_model_ctx).unwrap_or(32_768);
    let budget_mb = avail_ram_mb.saturating_sub(OS_HEADROOM_MB).saturating_sub(model_mb);

    let bytes_per_tok = if let Some(a) = arch {
        exact_kv_bytes_per_token(a, kv_quant)
    } else {
        // Conservative fallback KV estimate scaled by model weight size
        let rough_f16 = if model_mb >= 12_000 {
            160_000u64
        } else if model_mb >= 6_500 {
            96_000u64
        } else if model_mb >= 3_000 {
            65_536u64
        } else {
            32_768u64
        };
        match kv_quant.trim().to_ascii_lowercase().as_str() {
            "q4_0" | "q4_1" | "q4" => rough_f16 / 2,
            "q8_0" | "q8" => rough_f16,
            _ => rough_f16 * 2,
        }
    };

    if bytes_per_tok == 0 {
        return 2_048;
    }

    for &ctx in CANDIDATES {
        if ctx > max_allowed {
            continue;
        }
        // Compute buffer overhead + KV cache in MB
        let kv_mb = (u64::from(ctx).saturating_mul(bytes_per_tok)) / (1024 * 1024);
        let compute_overhead_mb = 512u64;
        if kv_mb.saturating_add(compute_overhead_mb) <= budget_mb {
            return ctx;
        }
    }

    2_048
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ModelProfile {
    pub tier: ModelTier,
    pub supports_think_param: bool,
    pub recommended_num_ctx: u32,
    pub recommended_num_predict: i32,
    pub recommended_num_keep: u32,
    pub use_mmap: bool,
    pub recommended_keep_alive: &'static str,
    pub recommended_kv_quant: &'static str,
    pub max_tools_per_turn: usize,
    pub min_free_ram_mb: u64,
    pub is_tight_12b_plus: bool,
    pub min_p: f32,
    pub top_p: f32,
    pub top_k: u32,
    pub num_batch: u32,
    pub num_thread: u32,
}

/// Build runtime parameter recommendations tailored to model architecture and usable system RAM.
/// Uses a default of 6 physical cores when the caller does not pass `physical_cores`.
pub fn build_model_profile(
    model_id: &str,
    size_bytes: Option<u64>,
    usable_ram_mb: u64,
) -> ModelProfile {
    build_model_profile_with_cores(model_id, size_bytes, usable_ram_mb, 6)
}

/// Build runtime parameter recommendations including exact physical CPU core count (`num_thread`).
pub fn build_model_profile_with_cores(
    model_id: &str,
    size_bytes: Option<u64>,
    usable_ram_mb: u64,
    physical_cores: u32,
) -> ModelProfile {
    let lower = model_id.to_ascii_lowercase();
    let supports_think_param =
        lower.contains("qwen3") || lower.contains("deepseek-r1") || lower.contains("qwq");
    let tier = infer_model_tier(model_id, size_bytes);
    let is_tight_12b_plus = size_bytes.unwrap_or(0) >= 6_800_000_000 && usable_ram_mb <= 16_500;
    let num_thread = physical_cores.clamp(2, 16);

    let (recommended_keep_alive, recommended_kv_quant) = match tier {
        ModelTier::Micro | ModelTier::Mid => ("15m", "q8_0"),
        ModelTier::Heavy | ModelTier::Ultra => {
            if usable_ram_mb <= 16_500 {
                ("5m", "q4_0")
            } else {
                ("5m", "q8_0")
            }
        }
    };

    if is_tight_12b_plus {
        ModelProfile {
            tier,
            supports_think_param,
            recommended_num_ctx: 4096,
            recommended_num_predict: 2048,
            recommended_num_keep: 420,
            use_mmap: true,
            recommended_keep_alive,
            recommended_kv_quant,
            max_tools_per_turn: 4,
            min_free_ram_mb: 8500,
            is_tight_12b_plus: true,
            min_p: 0.05,
            top_p: 1.0,
            top_k: 40,
            num_batch: 256,
            num_thread,
        }
    } else {
        ModelProfile {
            tier,
            supports_think_param,
            recommended_num_ctx: 8192,
            recommended_num_predict: 4096,
            recommended_num_keep: 420,
            use_mmap: true,
            recommended_keep_alive,
            recommended_kv_quant,
            max_tools_per_turn: 6,
            min_free_ram_mb: 6500,
            is_tight_12b_plus: false,
            min_p: 0.05,
            top_p: 1.0,
            top_k: 40,
            num_batch: 512,
            num_thread,
        }
    }
}

/// Estimate whether a model of `size_bytes` fits comfortably in `usable_ram_mb` alongside OS + KV cache.
pub fn estimate_ram_fit(size_bytes: Option<u64>, usable_ram_mb: u64) -> RamFitLevel {
    let Some(bytes) = size_bytes else {
        return RamFitLevel::Unknown;
    };
    if bytes == 0 || usable_ram_mb == 0 {
        return RamFitLevel::Unknown;
    }
    let model_mb = bytes / (1024 * 1024);
    // Reserve ~2.5 GB for Windows OS + KV cache + Raksaka for Optimal, ~1.2 GB minimum for Tight.
    if model_mb.saturating_add(2560) <= (usable_ram_mb * 80) / 100 {
        RamFitLevel::Optimal
    } else if model_mb.saturating_add(1280) <= usable_ram_mb {
        RamFitLevel::Tight
    } else {
        RamFitLevel::RiskOom
    }
}

#[derive(Debug, Clone, Default)]
pub struct DiscoveryReport {
    pub models: Vec<DiscoveredModel>,
    pub ollama_baked_tags: HashSet<String>,
    pub active_providers: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagsResponse {
    #[serde(default)]
    models: Vec<OllamaTagEntry>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagEntry {
    name: String,
    size: Option<u64>,
    #[serde(default)]
    details: Option<OllamaTagDetails>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagDetails {
    family: Option<String>,
    quantization_level: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiModelsResponse {
    #[serde(default)]
    data: Vec<OpenAiModelEntry>,
}

#[derive(Debug, Deserialize)]
struct OpenAiModelEntry {
    id: String,
}

/// Probe Ollama, LM Studio, llama.cpp/Jan, and an optional custom OpenAI-compatible endpoint in parallel (600ms timeout).
pub async fn discover_local_models(custom_endpoint: Option<&str>) -> DiscoveryReport {
    discover_from_endpoints(
        DEFAULT_OLLAMA_BASE_URL,
        "http://localhost:1234",
        &["http://localhost:8080", "http://localhost:1337"],
        custom_endpoint,
        true,
    )
    .await
}

pub async fn discover_from_endpoints(
    ollama_url: &str,
    lm_studio_url: &str,
    llamacpp_urls: &[&str],
    custom_endpoint: Option<&str>,
    allow_ollama_cli_fallback: bool,
) -> DiscoveryReport {
    let client = match reqwest::Client::builder()
        .use_rustls_tls()
        .timeout(Duration::from_millis(PROBE_TIMEOUT_MS))
        .connect_timeout(Duration::from_millis(PROBE_TIMEOUT_MS))
        .build()
    {
        Ok(c) => c,
        Err(_) => return DiscoveryReport::default(),
    };

    let custom_clean = custom_endpoint
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty());

    let llamacpp_fut = async {
        let mut all = Vec::new();
        for &ep in llamacpp_urls {
            let found = probe_openai_compat(&client, LocalProvider::LlamaCpp, ep).await;
            all.extend(found);
        }
        all
    };

    let custom_fut = async {
        match custom_clean.as_deref() {
            Some(ep) => probe_openai_compat(&client, LocalProvider::Custom, ep).await,
            None => Vec::new(),
        }
    };

    let (ollama_res, lm_studio_res, llamacpp_res, custom_res) = join!(
        probe_ollama(&client, ollama_url, allow_ollama_cli_fallback),
        probe_openai_compat(&client, LocalProvider::LmStudio, lm_studio_url),
        llamacpp_fut,
        custom_fut,
    );

    let mut report = DiscoveryReport::default();

    if ollama_res.reachable {
        report
            .active_providers
            .push(LocalProvider::Ollama.display_name().to_string());
    }
    for tag in ollama_res.baked_tags {
        report.ollama_baked_tags.insert(tag);
    }
    report.models.extend(ollama_res.models);

    if !lm_studio_res.is_empty() {
        report
            .active_providers
            .push(LocalProvider::LmStudio.display_name().to_string());
        report.models.extend(lm_studio_res);
    }

    if !llamacpp_res.is_empty() {
        report
            .active_providers
            .push(LocalProvider::LlamaCpp.display_name().to_string());
        report.models.extend(llamacpp_res);
    }

    if !custom_res.is_empty() {
        report
            .active_providers
            .push(LocalProvider::Custom.display_name().to_string());
        report.models.extend(custom_res);
    }

    report
}

struct OllamaProbeResult {
    reachable: bool,
    models: Vec<DiscoveredModel>,
    baked_tags: Vec<String>,
}

async fn probe_ollama(
    client: &reqwest::Client,
    base_url: &str,
    allow_cli_fallback: bool,
) -> OllamaProbeResult {
    let endpoint = base_url.trim_end_matches('/');
    let url = format!("{}/api/tags", endpoint);

    if let Ok(resp) = client.get(&url).send().await {
        if resp.status().is_success() {
            if let Ok(parsed) = resp.json::<OllamaTagsResponse>().await {
                let mut models = Vec::new();
                let mut baked_tags = Vec::new();
                for entry in parsed.models {
                    if is_raksaka_baked(&entry.name) {
                        baked_tags.push(entry.name);
                        continue;
                    }
                    let family = entry.details.as_ref().and_then(|d| d.family.clone());
                    let quant = entry
                        .details
                        .as_ref()
                        .and_then(|d| d.quantization_level.clone());
                    let supports_vision = guess_vision_from_name(&entry.name, family.as_deref());
                    models.push(DiscoveredModel {
                        id: entry.name,
                        provider: LocalProvider::Ollama,
                        endpoint: endpoint.to_string(),
                        size_bytes: entry.size,
                        supports_vision,
                        family,
                        quantization: quant,
                    });
                }
                return OllamaProbeResult {
                    reachable: true,
                    models,
                    baked_tags,
                };
            }
        }
    }

    if allow_cli_fallback {
        if let Some((models, baked_tags)) = probe_ollama_cli_fallback(endpoint) {
            return OllamaProbeResult {
                reachable: true,
                models,
                baked_tags,
            };
        }
    }

    OllamaProbeResult {
        reachable: false,
        models: Vec::new(),
        baked_tags: Vec::new(),
    }
}

fn probe_ollama_cli_fallback(endpoint: &str) -> Option<(Vec<DiscoveredModel>, Vec<String>)> {
    let mut cmd = Command::new("ollama");
    cmd.arg("list");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut models = Vec::new();
    let mut baked_tags = Vec::new();

    for (idx, line) in stdout.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || (idx == 0 && trimmed.starts_with("NAME")) {
            continue;
        }
        if let Some(name) = trimmed.split_whitespace().next() {
            if is_raksaka_baked(name) {
                baked_tags.push(name.to_string());
            } else {
                models.push(DiscoveredModel {
                    id: name.to_string(),
                    provider: LocalProvider::Ollama,
                    endpoint: endpoint.to_string(),
                    size_bytes: None,
                    supports_vision: guess_vision_from_name(name, None),
                    family: None,
                    quantization: None,
                });
            }
        }
    }

    Some((models, baked_tags))
}

async fn probe_openai_compat(
    client: &reqwest::Client,
    provider: LocalProvider,
    base_url: &str,
) -> Vec<DiscoveredModel> {
    let endpoint = base_url.trim_end_matches('/');
    let url = format!("{}/v1/models", endpoint);

    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(parsed) = resp.json::<OpenAiModelsResponse>().await else {
        return Vec::new();
    };

    parsed
        .data
        .into_iter()
        .map(|entry| {
            let vision = guess_vision_from_name(&entry.id, None);
            DiscoveredModel {
                id: entry.id,
                provider,
                endpoint: endpoint.to_string(),
                size_bytes: None,
                supports_vision: vision,
                family: None,
                quantization: None,
            }
        })
        .collect()
}

fn is_raksaka_baked(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with("raksaka-")
}

fn guess_vision_from_name(name: &str, family: Option<&str>) -> Option<bool> {
    let lower = name.to_ascii_lowercase();
    let fam_lower = family.map(|f| f.to_ascii_lowercase()).unwrap_or_default();
    if lower.contains("vl")
        || lower.contains("vision")
        || lower.contains("llava")
        || lower.contains("qwen3.5")
        || fam_lower.contains("vision")
        || fam_lower.contains("clip")
    {
        Some(true)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_json_server(body: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });
        format!("http://{}", addr)
    }

    #[test]
    fn build_model_profile_differentiates_gemma_12b_and_qwen35_9b() {
        let gemma = build_model_profile(
            "gemma-4-abliterated:12b",
            Some(7_600_000_000),
            14_028,
        );
        assert!(!gemma.supports_think_param);
        assert!(gemma.is_tight_12b_plus);
        assert_eq!(gemma.recommended_num_ctx, 4096);
        assert_eq!(gemma.recommended_num_predict, 2048);
        assert_eq!(gemma.max_tools_per_turn, 4);
        assert_eq!(gemma.min_free_ram_mb, 8500);
        assert_eq!(gemma.num_batch, 256);
        assert_eq!(gemma.num_thread, 6);
        assert!((gemma.min_p - 0.05).abs() < f32::EPSILON);
        assert!((gemma.top_p - 1.0).abs() < f32::EPSILON);
        assert_eq!(gemma.top_k, 40);

        let qwen = build_model_profile_with_cores(
            "huihui_ai/qwen3.5-abliterated:9b",
            Some(5_800_000_000),
            14_028,
            8,
        );
        assert!(qwen.supports_think_param);
        assert!(!qwen.is_tight_12b_plus);
        assert_eq!(qwen.recommended_num_ctx, 8192);
        assert_eq!(qwen.recommended_num_predict, 4096);
        assert_eq!(qwen.max_tools_per_turn, 6);
        assert_eq!(qwen.min_free_ram_mb, 6500);
        assert_eq!(qwen.num_batch, 512);
        assert_eq!(qwen.num_thread, 8);
        assert_eq!(qwen.tier, ModelTier::Mid);
        assert_eq!(qwen.recommended_keep_alive, "15m");
        assert_eq!(qwen.recommended_kv_quant, "q8_0");
        assert_eq!(gemma.tier, ModelTier::Heavy);
        assert_eq!(gemma.recommended_keep_alive, "5m");
        assert_eq!(gemma.recommended_kv_quant, "q4_0");
        assert!(gemma.use_mmap);
    }

    #[test]
    fn exact_kv_bytes_formula_matches_llama31_8b_spec() {
        let model_info = serde_json::json!({
            "llama.block_count": 32,
            "llama.attention.head_count": 32,
            "llama.attention.head_count_kv": 8,
            "llama.attention.key_length": 128,
            "llama.context_length": 131072
        });
        let arch = parse_kv_architecture(&model_info).unwrap();
        assert_eq!(arch.n_layers, 32);
        assert_eq!(arch.n_kv_heads, 8);
        assert_eq!(arch.head_dim, 128);

        let bpt_q8 = exact_kv_bytes_per_token(&arch, "q8_0");
        assert_eq!(bpt_q8, 65_536);
        assert_eq!(bpt_q8 * 32_768, 2 * 1024 * 1024 * 1024); // 2.0 GiB @ 32K
        assert_eq!(exact_kv_bytes_per_token(&arch, "q4_0"), 32_768);
        assert_eq!(exact_kv_bytes_per_token(&arch, "f16"), 131_072);
    }

    #[test]
    fn compute_optimal_num_ctx_scales_across_3b_9b_12b_32b() {
        let arch_3b = KvArchitecture { n_layers: 28, n_kv_heads: 4, head_dim: 128, max_model_ctx: 32_768 };
        let ctx_3b = compute_optimal_num_ctx(Some(&arch_3b), Some(2_000_000_000), 12_000, "q8_0");
        assert_eq!(ctx_3b, 32_768);

        let arch_9b = KvArchitecture { n_layers: 32, n_kv_heads: 8, head_dim: 128, max_model_ctx: 32_768 };
        let ctx_9b = compute_optimal_num_ctx(Some(&arch_9b), Some(5_800_000_000), 10_500, "q8_0");
        assert!(ctx_9b >= 8_192);

        let arch_12b = KvArchitecture { n_layers: 48, n_kv_heads: 8, head_dim: 128, max_model_ctx: 32_768 };
        let ctx_12b = compute_optimal_num_ctx(Some(&arch_12b), Some(7_600_000_000), 10_500, "q4_0");
        assert!((2_048..=16_384).contains(&ctx_12b));

        let arch_32b = KvArchitecture { n_layers: 64, n_kv_heads: 8, head_dim: 128, max_model_ctx: 32_768 };
        let ctx_32b = compute_optimal_num_ctx(Some(&arch_32b), Some(19_000_000_000), 14_028, "q4_0");
        assert_eq!(ctx_32b, 2_048);
    }

    #[test]
    fn ram_fit_estimates_optimal_tight_and_risk() {
        let usable_13_7gb = 14028;
        let model_5gb = 5 * 1024 * 1024 * 1024;
        let model_12gb = 12 * 1024 * 1024 * 1024;
        let model_14gb = 14 * 1024 * 1024 * 1024;

        assert_eq!(estimate_ram_fit(Some(model_5gb), usable_13_7gb), RamFitLevel::Optimal);
        assert_eq!(estimate_ram_fit(Some(model_12gb), usable_13_7gb), RamFitLevel::Tight);
        assert_eq!(estimate_ram_fit(Some(model_14gb), usable_13_7gb), RamFitLevel::RiskOom);
        assert_eq!(estimate_ram_fit(None, usable_13_7gb), RamFitLevel::Unknown);
    }

    #[tokio::test]
    async fn discovers_ollama_and_lm_studio_and_separates_baked_tags() {
        let ollama_url = spawn_json_server(
            r#"{"models":[{"name":"huihui_ai/qwen3.5-abliterated:9b","size":6000000000,"details":{"family":"qwen3.5","quantization_level":"Q4_K_M"}},{"name":"raksaka-qwen3.5:9b","size":6000000000}]}"#.into(),
        )
        .await;
        let lm_studio_url =
            spawn_json_server(r#"{"data":[{"id":"qwen2.5-coder-7b-instruct"}]}"#.into()).await;

        let report = discover_from_endpoints(
            &ollama_url,
            &lm_studio_url,
            &[],
            None,
            false,
        )
        .await;

        assert!(report.ollama_baked_tags.contains("raksaka-qwen3.5:9b"));
        assert_eq!(report.models.len(), 2);
        assert!(report
            .models
            .iter()
            .any(|m| m.id == "huihui_ai/qwen3.5-abliterated:9b" && m.provider == LocalProvider::Ollama));
        assert!(report
            .models
            .iter()
            .any(|m| m.id == "qwen2.5-coder-7b-instruct" && m.provider == LocalProvider::LmStudio));
    }
}
