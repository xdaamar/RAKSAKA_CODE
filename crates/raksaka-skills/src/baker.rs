use std::path::Path;
use std::time::Instant;
use thiserror::Error;
use tokio_util::sync::CancellationToken;

use raksaka_llm::{
    repair_tool_json, ChatMessage, ChatOptions, ChatRequest, CreateModelRequest, LlmError,
    OllamaClient,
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

#[derive(Debug, Clone)]
pub struct CalibrationConfig {
    pub base_model: String,
    pub target_model: String,
    pub system_prompt: String,
    pub num_ctx: u32,
    pub temperature: f32,
    pub top_p: f32,
    pub repeat_penalty: f32,
}

impl Default for CalibrationConfig {
    fn default() -> Self {
        Self {
            base_model: DEFAULT_BASE_MODEL.to_string(),
            target_model: DEFAULT_BAKED_MODEL.to_string(),
            system_prompt: BUILTIN_CORE_FALLBACK.trim().to_string(),
            num_ctx: 8192,
            temperature: 0.2,
            top_p: 0.9,
            repeat_penalty: 1.08,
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
}

pub fn load_builtin_core_prompt(path: Option<&Path>) -> Result<String, std::io::Error> {
    match path {
        Some(p) => Ok(std::fs::read_to_string(p)?.trim().to_string()),
        None => Ok(BUILTIN_CORE_FALLBACK.trim().to_string()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmokeCheckResult {
    pub has_tuan_damar: bool,
    pub has_skill_header: bool,
}

impl SmokeCheckResult {
    pub fn passed(&self) -> bool {
        self.has_tuan_damar && self.has_skill_header
    }
}

#[derive(Debug, Clone)]
pub struct CalibrationReport {
    pub model: String,
    pub duration_ms: u64,
    pub has_tuan_damar: bool,
    pub has_skill_header: bool,
    pub has_valid_tool_json: bool,
    pub smoke_test_passed: bool,
    pub raw_smoke_response: String,
}

pub fn verify_smoke_response(text: &str) -> SmokeCheckResult {
    let lower = text.to_ascii_lowercase();
    let has_tuan_damar = lower.contains("tuan damar");
    let has_skill_header = text.lines().any(|line| {
        let trimmed = line.trim();
        trimmed
            .to_ascii_uppercase()
            .starts_with("SKILL YANG DIPAKAI:")
    });
    SmokeCheckResult {
        has_tuan_damar,
        has_skill_header,
    }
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

    let parameters = serde_json::json!({
        "num_ctx": config.num_ctx,
        "temperature": config.temperature,
        "top_p": config.top_p,
        "repeat_penalty": config.repeat_penalty,
    });

    client
        .create_model(CreateModelRequest {
            model: config.target_model.clone(),
            from: config.base_model.clone(),
            system: Some(config.system_prompt.clone()),
            parameters: Some(parameters),
            stream: false,
        })
        .await?;

    // Smoke test 1: Persona ("Tuan Damar") + Mandatory Header ("SKILL YANG DIPAKAI:")
    let smoke_req = ChatRequest {
        model: config.target_model.clone(),
        messages: vec![ChatMessage::user(
            "Tes kalibrasi singkat, sapa aku dan laporkan status skill.",
        )],
        stream: false,
        think: Some(false),
        tools: None,
        options: Some(ChatOptions {
            num_ctx: Some(config.num_ctx),
            temperature: Some(config.temperature),
            top_p: Some(config.top_p),
            repeat_penalty: Some(config.repeat_penalty),
        }),
        keep_alive: None,
    };

    let smoke_resp = client.chat_once(smoke_req, cancel.clone()).await?;
    let raw_smoke_response = smoke_resp
        .message
        .as_ref()
        .map(|m| m.content.clone())
        .unwrap_or_default();
    let check1 = verify_smoke_response(&raw_smoke_response);

    // Smoke test 2: Mini JSON tool-call format verification
    let tool_req = ChatRequest {
        model: config.target_model.clone(),
        messages: vec![ChatMessage::user(
            "Keluarkan JSON tool call valid saja tanpa teks lain: {\"tool\": \"read_range\", \"path\": \"Cargo.toml\"}",
        )],
        stream: false,
        think: Some(false),
        tools: None,
        options: Some(ChatOptions {
            num_ctx: Some(config.num_ctx),
            temperature: Some(0.0),
            top_p: Some(config.top_p),
            repeat_penalty: Some(config.repeat_penalty),
        }),
        keep_alive: None,
    };

    let tool_resp = client.chat_once(tool_req, cancel).await?;
    let tool_msg = tool_resp.message.unwrap_or_default();
    let tool_calls_present = tool_msg
        .tool_calls
        .as_ref()
        .is_some_and(|calls| !calls.is_empty());
    let has_valid_tool_json = verify_tool_json_response(&tool_msg.content, tool_calls_present);

    let smoke_test_passed = check1.passed() && has_valid_tool_json;
    let duration_ms = started.elapsed().as_millis() as u64;

    if !smoke_test_passed {
        return Err(BakerError::SmokeTestFailed {
            reason: format!(
                "tuan_damar={}, skill_header={}, valid_tool_json={}",
                check1.has_tuan_damar, check1.has_skill_header, has_valid_tool_json
            ),
        });
    }

    Ok(CalibrationReport {
        model: config.target_model.clone(),
        duration_ms,
        has_tuan_damar: check1.has_tuan_damar,
        has_skill_header: check1.has_skill_header,
        has_valid_tool_json,
        smoke_test_passed,
        raw_smoke_response,
    })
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
        let cfg = CalibrationConfig::default();
        assert_eq!(cfg.base_model, "huihui_ai/qwen3.5-abliterated:9b");
        assert_eq!(cfg.target_model, "raksaka-qwen3.5:9b");
        assert_eq!(cfg.num_ctx, 8192);
        assert!((cfg.temperature - 0.2).abs() < f32::EPSILON);
        assert!((cfg.top_p - 0.9).abs() < f32::EPSILON);
        assert!((cfg.repeat_penalty - 1.08).abs() < f32::EPSILON);
        assert!(cfg.system_prompt.contains("Tuan Damar"));
        assert!(cfg.system_prompt.contains("SKILL YANG DIPAKAI:"));
    }

    #[test]
    fn smoke_response_checks_tuan_damar_and_skill_header() {
        let ok = "SKILL YANG DIPAKAI: Tidak Ada (Direct)\n\nSiap Tuan Damar, semua skill aktif!";
        let res = verify_smoke_response(ok);
        assert!(res.passed());

        let missing_header = "Siap Tuan Damar!";
        assert!(!verify_smoke_response(missing_header).passed());

        let missing_persona = "SKILL YANG DIPAKAI: Tidak Ada (Direct)\n\nSiap bos!";
        assert!(!verify_smoke_response(missing_persona).passed());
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
        let cfg = CalibrationConfig::default();
        let report = calibrate_brain(&client, &cfg, CancellationToken::new())
            .await
            .unwrap();

        assert!(report.smoke_test_passed);
        assert!(report.has_tuan_damar);
        assert!(report.has_skill_header);
        assert!(report.has_valid_tool_json);
    }
}
