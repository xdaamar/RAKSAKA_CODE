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

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ModelProfile {
    pub supports_think_param: bool,
    pub recommended_num_ctx: u32,
    pub recommended_num_predict: i32,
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
    let is_tight_12b_plus = size_bytes.unwrap_or(0) >= 6_800_000_000 && usable_ram_mb <= 16_500;
    let num_thread = physical_cores.clamp(2, 16);

    if is_tight_12b_plus {
        ModelProfile {
            supports_think_param,
            recommended_num_ctx: 4096,
            recommended_num_predict: 2048,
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
            supports_think_param,
            recommended_num_ctx: 8192,
            recommended_num_predict: 4096,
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
