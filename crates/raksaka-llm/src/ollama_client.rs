use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use thiserror::Error;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub const DEFAULT_OLLAMA_BASE_URL: &str = "http://localhost:11434";

#[derive(Debug, Error)]
pub enum LlmError {
    #[error("HTTP transport error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Ollama API returned status {status}: {body}")]
    ApiStatus { status: u16, body: String },

    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Stream cancelled")]
    Cancelled,

    #[error("Invalid base URL: {0}")]
    InvalidUrl(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OllamaToolFunction {
    pub name: String,
    pub arguments: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OllamaToolCall {
    pub function: OllamaToolFunction,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<OllamaToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
}

impl ChatMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: content.into(),
            ..Default::default()
        }
    }

    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".to_string(),
            content: content.into(),
            ..Default::default()
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: content.into(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChatOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_ctx: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_predict: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_keep: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_mmap: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_gpu: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_thread: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_batch: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat_penalty: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub think: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<ChatOptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_alive: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChatResponse {
    pub model: Option<String>,
    pub message: Option<ChatMessage>,
    #[serde(default)]
    pub done: bool,
    pub done_reason: Option<String>,
    pub eval_count: Option<u64>,
    pub eval_duration: Option<u64>,
    pub prompt_eval_count: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct ChatStreamChunk {
    pub thinking_delta: Option<String>,
    pub content_delta: Option<String>,
    pub tool_calls: Vec<OllamaToolCall>,
    pub done: bool,
    pub done_reason: Option<String>,
    pub eval_count: Option<u64>,
    pub eval_duration: Option<u64>,
}

impl ChatStreamChunk {
    pub fn tokens_per_sec(&self) -> Option<f32> {
        match (self.eval_count, self.eval_duration) {
            (Some(count), Some(ns)) if ns > 0 => {
                Some((count as f64 / (ns as f64 / 1_000_000_000.0)) as f32)
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CreateModelRequest {
    pub model: String,
    pub from: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameters: Option<serde_json::Value>,
    pub stream: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateModelResponse {
    pub status: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ShowModelResponse {
    #[serde(default)]
    pub capabilities: Vec<String>,
    pub projector_info: Option<serde_json::Value>,
    pub model_info: Option<serde_json::Value>,
    pub details: Option<serde_json::Value>,
    pub template: Option<String>,
    pub system: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelTag {
    pub name: String,
    pub size: Option<u64>,
    pub digest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct TagsEnvelope {
    #[serde(default)]
    models: Vec<ModelTag>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RunningModel {
    pub name: String,
    pub model: Option<String>,
    pub size: Option<u64>,
    pub size_vram: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
struct PsEnvelope {
    #[serde(default)]
    models: Vec<RunningModel>,
}

#[derive(Debug, Clone, Serialize)]
struct GenerateUnloadRequest<'a> {
    model: &'a str,
    prompt: &'a str,
    keep_alive: u8,
    stream: bool,
}

/// Stateful splitter for inline `<think>...</think>` tags across streamed chunks.
#[derive(Debug, Default)]
pub struct ThinkTagSplitter {
    in_think: bool,
    pending: String,
}

impl ThinkTagSplitter {
    const OPEN_TAG: &'static str = "<think>";
    const CLOSE_TAG: &'static str = "</think>";

    pub fn new() -> Self {
        Self::default()
    }

    /// Push a raw content delta and return `(thinking_delta, visible_content_delta)`.
    pub fn push(&mut self, input: &str) -> (String, String) {
        self.pending.push_str(input);
        let mut thinking = String::new();
        let mut visible = String::new();

        loop {
            if self.in_think {
                if let Some(idx) = self.pending.find(Self::CLOSE_TAG) {
                    thinking.push_str(&self.pending[..idx]);
                    self.pending.drain(..idx + Self::CLOSE_TAG.len());
                    self.in_think = false;
                } else {
                    let keep = trailing_partial_prefix(&self.pending, Self::CLOSE_TAG);
                    let emit_len = self.pending.len() - keep;
                    if emit_len > 0 {
                        thinking.push_str(&self.pending[..emit_len]);
                        self.pending.drain(..emit_len);
                    }
                    break;
                }
            } else if let Some(idx) = self.pending.find(Self::OPEN_TAG) {
                visible.push_str(&self.pending[..idx]);
                self.pending.drain(..idx + Self::OPEN_TAG.len());
                self.in_think = true;
            } else {
                let keep = trailing_partial_prefix(&self.pending, Self::OPEN_TAG);
                let emit_len = self.pending.len() - keep;
                if emit_len > 0 {
                    visible.push_str(&self.pending[..emit_len]);
                    self.pending.drain(..emit_len);
                }
                break;
            }
        }

        (thinking, visible)
    }

    /// Flush any remaining buffered text when stream ends.
    pub fn finish(&mut self) -> (String, String) {
        let rest = std::mem::take(&mut self.pending);
        if self.in_think {
            (rest, String::new())
        } else {
            (String::new(), rest)
        }
    }
}

fn trailing_partial_prefix(haystack: &str, tag: &str) -> usize {
    let max_len = haystack.len().min(tag.len().saturating_sub(1));
    for len in (1..=max_len).rev() {
        if haystack.is_char_boundary(haystack.len() - len)
            && tag.is_char_boundary(len)
            && haystack.ends_with(&tag[..len])
        {
            return len;
        }
    }
    0
}

#[derive(Debug, Clone)]
pub struct OllamaClient {
    http: reqwest::Client,
    base_url: String,
}

impl OllamaClient {
    pub fn new(base_url: impl Into<String>) -> Result<Self, LlmError> {
        let raw = base_url.into();
        let trimmed = raw.trim().trim_end_matches('/').to_string();
        if trimmed.is_empty() || (!trimmed.starts_with("http://") && !trimmed.starts_with("https://")) {
            return Err(LlmError::InvalidUrl(raw));
        }
        let http = reqwest::Client::builder()
            .use_rustls_tls()
            .connect_timeout(Duration::from_secs(5))
            .build()?;
        Ok(Self {
            http,
            base_url: trimmed,
        })
    }

    pub fn default_local() -> Result<Self, LlmError> {
        Self::new(DEFAULT_OLLAMA_BASE_URL)
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    fn endpoint(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    /// Stream `/api/chat` (supports NDJSON and SSE `data:` lines), cancellable via `CancellationToken`.
    pub async fn chat_stream(
        &self,
        mut req: ChatRequest,
        cancel: CancellationToken,
    ) -> Result<mpsc::Receiver<Result<ChatStreamChunk, LlmError>>, LlmError> {
        req.stream = true;
        let resp = tokio::select! {
            _ = cancel.cancelled() => return Err(LlmError::Cancelled),
            res = self.http.post(self.endpoint("/api/chat")).json(&req).send() => res?,
        };

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(LlmError::ApiStatus {
                status: status.as_u16(),
                body,
            });
        }

        let (tx, rx) = mpsc::channel(64);
        let mut byte_stream = resp.bytes_stream();

        tokio::spawn(async move {
            let mut raw_buf: Vec<u8> = Vec::new();
            let mut splitter = ThinkTagSplitter::new();

            loop {
                let next_item = tokio::select! {
                    _ = cancel.cancelled() => {
                        let _ = tx.send(Err(LlmError::Cancelled)).await;
                        return;
                    }
                    item = byte_stream.next() => item,
                };

                match next_item {
                    Some(Ok(bytes)) => {
                        raw_buf.extend_from_slice(&bytes);

                        while let Some(nl_pos) = raw_buf.iter().position(|&b| b == b'\n') {
                            let line_bytes: Vec<u8> = raw_buf.drain(..=nl_pos).collect();
                            let line_lossy = String::from_utf8_lossy(&line_bytes);
                            let raw_line = line_lossy.trim();

                            if let Some(parsed) = parse_stream_line(raw_line, &mut splitter) {
                                let is_done = parsed.as_ref().map(|c| c.done).unwrap_or(false);
                                if tx.send(parsed).await.is_err() {
                                    return;
                                }
                                if is_done {
                                    return;
                                }
                            }
                        }
                    }
                    Some(Err(err)) => {
                        let _ = tx.send(Err(LlmError::Http(err))).await;
                        return;
                    }
                    None => {
                        if !raw_buf.is_empty() {
                            let tail_lossy = String::from_utf8_lossy(&raw_buf);
                            let tail = tail_lossy.trim();
                            if !tail.is_empty() {
                                if let Some(parsed) = parse_stream_line(tail, &mut splitter) {
                                    let _ = tx.send(parsed).await;
                                }
                            }
                            raw_buf.clear();
                        }
                        let (rem_think, rem_vis) = splitter.finish();
                        if !rem_think.is_empty() || !rem_vis.is_empty() {
                            let _ = tx
                                .send(Ok(ChatStreamChunk {
                                    thinking_delta: (!rem_think.is_empty()).then_some(rem_think),
                                    content_delta: (!rem_vis.is_empty()).then_some(rem_vis),
                                    done: false,
                                    ..Default::default()
                                }))
                                .await;
                        }
                        return;
                    }
                }
            }
        });

        Ok(rx)
    }

    /// Non-streaming `/api/chat` call with cancellation support.
    pub async fn chat_once(
        &self,
        mut req: ChatRequest,
        cancel: CancellationToken,
    ) -> Result<ChatResponse, LlmError> {
        req.stream = false;
        let resp = tokio::select! {
            _ = cancel.cancelled() => return Err(LlmError::Cancelled),
            res = self.http.post(self.endpoint("/api/chat")).json(&req).send() => res?,
        };

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(LlmError::ApiStatus {
                status: status.as_u16(),
                body,
            });
        }
        Ok(resp.json::<ChatResponse>().await?)
    }

    /// `POST /api/show` to inspect model capabilities, `projector_info`, and metadata.
    pub async fn show_model(&self, model: &str) -> Result<ShowModelResponse, LlmError> {
        let resp = self
            .http
            .post(self.endpoint("/api/show"))
            .json(&serde_json::json!({ "model": model }))
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(LlmError::ApiStatus {
                status: status.as_u16(),
                body,
            });
        }
        Ok(resp.json::<ShowModelResponse>().await?)
    }

    /// `POST /api/create` for 1-Click Brain Calibration (zero disk weight duplication).
    pub async fn create_model(
        &self,
        mut req: CreateModelRequest,
    ) -> Result<CreateModelResponse, LlmError> {
        req.stream = false;
        let resp = self
            .http
            .post(self.endpoint("/api/create"))
            .json(&req)
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(LlmError::ApiStatus {
                status: status.as_u16(),
                body,
            });
        }
        Ok(resp.json::<CreateModelResponse>().await?)
    }

    /// `POST /api/generate` with `keep_alive: 0` to immediately unload model from RAM/VRAM.
    pub async fn unload_model(&self, model: &str) -> Result<(), LlmError> {
        let payload = GenerateUnloadRequest {
            model,
            prompt: "",
            keep_alive: 0,
            stream: false,
        };
        let resp = self
            .http
            .post(self.endpoint("/api/generate"))
            .json(&payload)
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(LlmError::ApiStatus {
                status: status.as_u16(),
                body,
            });
        }
        Ok(())
    }

    /// `GET /api/tags` to list locally available models.
    pub async fn list_tags(&self) -> Result<Vec<ModelTag>, LlmError> {
        let resp = self.http.get(self.endpoint("/api/tags")).send().await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(LlmError::ApiStatus {
                status: status.as_u16(),
                body,
            });
        }
        Ok(resp.json::<TagsEnvelope>().await?.models)
    }

    /// `GET /api/ps` to list currently loaded models in memory.
    pub async fn list_ps(&self) -> Result<Vec<RunningModel>, LlmError> {
        let resp = self.http.get(self.endpoint("/api/ps")).send().await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(LlmError::ApiStatus {
                status: status.as_u16(),
                body,
            });
        }
        Ok(resp.json::<PsEnvelope>().await?.models)
    }
}

/// Stream `POST <endpoint>/v1/chat/completions` (`stream: true`) for LM Studio / llama.cpp / OpenAI-compatible servers.
pub async fn chat_stream_openai_compat(
    endpoint: &str,
    req: ChatRequest,
    cancel: CancellationToken,
) -> Result<mpsc::Receiver<Result<ChatStreamChunk, LlmError>>, LlmError> {
    let base = endpoint.trim().trim_end_matches('/');
    if base.is_empty() || (!base.starts_with("http://") && !base.starts_with("https://")) {
        return Err(LlmError::InvalidUrl(endpoint.to_string()));
    }
    let http = reqwest::Client::builder()
        .use_rustls_tls()
        .connect_timeout(Duration::from_secs(5))
        .build()?;

    let url = format!("{}/v1/chat/completions", base);
    let body = build_openai_chat_payload(&req, true);

    let resp = tokio::select! {
        _ = cancel.cancelled() => return Err(LlmError::Cancelled),
        res = http.post(&url).json(&body).send() => res?,
    };

    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(LlmError::ApiStatus {
            status: status.as_u16(),
            body: err_body,
        });
    }

    let (tx, rx) = mpsc::channel(64);
    let mut byte_stream = resp.bytes_stream();

    tokio::spawn(async move {
        let mut raw_buf: Vec<u8> = Vec::new();
        let mut splitter = ThinkTagSplitter::new();
        let mut pending_tools: Vec<(String, String)> = Vec::new();

        loop {
            let next_item = tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = tx.send(Err(LlmError::Cancelled)).await;
                    return;
                }
                item = byte_stream.next() => item,
            };

            match next_item {
                Some(Ok(bytes)) => {
                    raw_buf.extend_from_slice(&bytes);

                    while let Some(nl_pos) = raw_buf.iter().position(|&b| b == b'\n') {
                        let line_bytes: Vec<u8> = raw_buf.drain(..=nl_pos).collect();
                        let line_lossy = String::from_utf8_lossy(&line_bytes);
                        let raw_line = line_lossy.trim();

                        if let Some(parsed) = parse_openai_sse_line(
                            raw_line,
                            &mut splitter,
                            &mut pending_tools,
                        ) {
                            let is_done = parsed.as_ref().map(|c| c.done).unwrap_or(false);
                            if tx.send(parsed).await.is_err() {
                                return;
                            }
                            if is_done {
                                return;
                            }
                        }
                    }
                }
                Some(Err(err)) => {
                    let _ = tx.send(Err(LlmError::Http(err))).await;
                    return;
                }
                None => {
                    if !raw_buf.is_empty() {
                        let tail_lossy = String::from_utf8_lossy(&raw_buf);
                        let tail = tail_lossy.trim();
                        if !tail.is_empty() {
                            if let Some(parsed) =
                                parse_openai_sse_line(tail, &mut splitter, &mut pending_tools)
                            {
                                let _ = tx.send(parsed).await;
                            }
                        }
                        raw_buf.clear();
                    }
                    let (rem_think, rem_vis) = splitter.finish();
                    let finalized_tools = finalize_pending_openai_tools(&mut pending_tools);
                    if !rem_think.is_empty() || !rem_vis.is_empty() || !finalized_tools.is_empty() {
                        let _ = tx
                            .send(Ok(ChatStreamChunk {
                                thinking_delta: (!rem_think.is_empty()).then_some(rem_think),
                                content_delta: (!rem_vis.is_empty()).then_some(rem_vis),
                                tool_calls: finalized_tools,
                                done: true,
                                ..Default::default()
                            }))
                            .await;
                    }
                    return;
                }
            }
        }
    });

    Ok(rx)
}

/// Non-streaming `POST <endpoint>/v1/chat/completions` (`stream: false`) for OpenAI-compatible servers.
pub async fn chat_once_openai_compat(
    endpoint: &str,
    req: ChatRequest,
    cancel: CancellationToken,
) -> Result<ChatResponse, LlmError> {
    let base = endpoint.trim().trim_end_matches('/');
    if base.is_empty() || (!base.starts_with("http://") && !base.starts_with("https://")) {
        return Err(LlmError::InvalidUrl(endpoint.to_string()));
    }
    let http = reqwest::Client::builder()
        .use_rustls_tls()
        .connect_timeout(Duration::from_secs(5))
        .build()?;

    let url = format!("{}/v1/chat/completions", base);
    let body = build_openai_chat_payload(&req, false);

    let resp = tokio::select! {
        _ = cancel.cancelled() => return Err(LlmError::Cancelled),
        res = http.post(&url).json(&body).send() => res?,
    };

    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(LlmError::ApiStatus {
            status: status.as_u16(),
            body: err_body,
        });
    }

    let val: serde_json::Value = resp.json().await?;
    let msg_obj = &val["choices"][0]["message"];
    let content = msg_obj["content"].as_str().unwrap_or("").to_string();
    let thinking = msg_obj["reasoning_content"]
        .as_str()
        .map(ToString::to_string);

    let tool_calls = msg_obj["tool_calls"].as_array().map(|arr| {
        arr.iter()
            .filter_map(|tc| {
                let name = tc["function"]["name"].as_str()?.to_string();
                let args_val = match &tc["function"]["arguments"] {
                    serde_json::Value::String(s) => {
                        serde_json::from_str(s).unwrap_or(serde_json::Value::String(s.clone()))
                    }
                    other => other.clone(),
                };
                Some(OllamaToolCall {
                    function: OllamaToolFunction {
                        name,
                        arguments: args_val,
                    },
                })
            })
            .collect()
    });

    Ok(ChatResponse {
        model: val["model"].as_str().map(ToString::to_string),
        message: Some(ChatMessage {
            role: msg_obj["role"].as_str().unwrap_or("assistant").to_string(),
            content,
            images: None,
            tool_calls,
            thinking,
        }),
        done: true,
        done_reason: val["choices"][0]["finish_reason"]
            .as_str()
            .map(ToString::to_string),
        eval_count: val["usage"]["completion_tokens"].as_u64(),
        eval_duration: None,
        prompt_eval_count: val["usage"]["prompt_tokens"].as_u64(),
    })
}

fn build_openai_chat_payload(req: &ChatRequest, stream: bool) -> serde_json::Value {
    let messages: Vec<serde_json::Value> = req
        .messages
        .iter()
        .map(|m| {
            if let Some(imgs) = &m.images {
                if !imgs.is_empty() {
                    let mut parts = vec![serde_json::json!({
                        "type": "text",
                        "text": m.content,
                    })];
                    for b64 in imgs {
                        parts.push(serde_json::json!({
                            "type": "image_url",
                            "image_url": { "url": format!("data:image/png;base64,{}", b64) }
                        }));
                    }
                    return serde_json::json!({
                        "role": m.role,
                        "content": parts,
                    });
                }
            }
            serde_json::json!({
                "role": m.role,
                "content": m.content,
            })
        })
        .collect();

    let mut payload = serde_json::json!({
        "model": req.model,
        "messages": messages,
        "stream": stream,
    });
    if let Some(tools) = &req.tools {
        if !tools.is_empty() {
            payload["tools"] = serde_json::Value::Array(tools.clone());
        }
    }
    if let Some(opts) = &req.options {
        if let Some(t) = opts.temperature {
            payload["temperature"] = serde_json::json!(t);
        }
        if let Some(tp) = opts.top_p {
            payload["top_p"] = serde_json::json!(tp);
        }
    }
    payload
}

fn parse_openai_sse_line(
    raw_line: &str,
    splitter: &mut ThinkTagSplitter,
    pending_tools: &mut Vec<(String, String)>,
) -> Option<Result<ChatStreamChunk, LlmError>> {
    if raw_line.is_empty() || raw_line.starts_with(':') {
        return None;
    }
    let json_str = raw_line
        .strip_prefix("data:")
        .map(str::trim)
        .unwrap_or(raw_line);
    if json_str.is_empty() {
        return None;
    }
    if json_str == "[DONE]" {
        let (rem_think, rem_vis) = splitter.finish();
        let tool_calls = finalize_pending_openai_tools(pending_tools);
        return Some(Ok(ChatStreamChunk {
            thinking_delta: (!rem_think.is_empty()).then_some(rem_think),
            content_delta: (!rem_vis.is_empty()).then_some(rem_vis),
            tool_calls,
            done: true,
            ..Default::default()
        }));
    }

    let val: serde_json::Value = match serde_json::from_str(json_str) {
        Ok(v) => v,
        Err(err) => return Some(Err(LlmError::Json(err))),
    };

    let choice = &val["choices"][0];
    let delta = &choice["delta"];
    let mut combined_think = String::new();
    let mut visible_content = String::new();

    if let Some(rc) = delta["reasoning_content"].as_str() {
        combined_think.push_str(rc);
    }
    if let Some(c) = delta["content"].as_str() {
        let (tag_think, vis) = splitter.push(c);
        combined_think.push_str(&tag_think);
        visible_content.push_str(&vis);
    }

    if let Some(tc_arr) = delta["tool_calls"].as_array() {
        for tc in tc_arr {
            let idx = tc["index"].as_u64().unwrap_or(0) as usize;
            while pending_tools.len() <= idx {
                pending_tools.push((String::new(), String::new()));
            }
            if let Some(name) = tc["function"]["name"].as_str() {
                pending_tools[idx].0.push_str(name);
            }
            if let Some(args) = tc["function"]["arguments"].as_str() {
                pending_tools[idx].1.push_str(args);
            }
        }
    }

    let finish_reason = choice["finish_reason"].as_str().map(ToString::to_string);
    let finished = finish_reason.is_some();
    let tool_calls = if finished {
        let (rem_think, rem_vis) = splitter.finish();
        combined_think.push_str(&rem_think);
        visible_content.push_str(&rem_vis);
        finalize_pending_openai_tools(pending_tools)
    } else {
        Vec::new()
    };

    Some(Ok(ChatStreamChunk {
        thinking_delta: (!combined_think.is_empty()).then_some(combined_think),
        content_delta: (!visible_content.is_empty()).then_some(visible_content),
        tool_calls,
        done: finished,
        done_reason: finish_reason,
        eval_count: val["usage"]["completion_tokens"].as_u64(),
        eval_duration: None,
    }))
}

fn finalize_pending_openai_tools(pending: &mut Vec<(String, String)>) -> Vec<OllamaToolCall> {
    let items = std::mem::take(pending);
    items
        .into_iter()
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, args_str)| {
            let arguments = serde_json::from_str(&args_str)
                .unwrap_or(serde_json::Value::String(args_str));
            OllamaToolCall {
                function: OllamaToolFunction { name, arguments },
            }
        })
        .collect()
}

fn parse_stream_line(
    raw_line: &str,
    splitter: &mut ThinkTagSplitter,
) -> Option<Result<ChatStreamChunk, LlmError>> {
    if raw_line.is_empty() || raw_line.starts_with(':') {
        return None;
    }
    let json_str = raw_line
        .strip_prefix("data:")
        .map(str::trim)
        .unwrap_or(raw_line);
    if json_str.is_empty() || json_str == "[DONE]" {
        return None;
    }

    match serde_json::from_str::<ChatResponse>(json_str) {
        Ok(resp) => {
            let mut combined_think = String::new();
            let mut visible_content = String::new();
            let mut tool_calls = Vec::new();

            if let Some(msg) = resp.message {
                if let Some(t) = msg.thinking {
                    combined_think.push_str(&t);
                }
                if !msg.content.is_empty() {
                    let (tag_think, vis) = splitter.push(&msg.content);
                    combined_think.push_str(&tag_think);
                    visible_content.push_str(&vis);
                }
                if let Some(calls) = msg.tool_calls {
                    tool_calls = calls;
                }
            }

            if resp.done {
                let (rem_think, rem_vis) = splitter.finish();
                combined_think.push_str(&rem_think);
                visible_content.push_str(&rem_vis);
            }

            Some(Ok(ChatStreamChunk {
                thinking_delta: (!combined_think.is_empty()).then_some(combined_think),
                content_delta: (!visible_content.is_empty()).then_some(visible_content),
                tool_calls,
                done: resp.done,
                done_reason: resp.done_reason,
                eval_count: resp.eval_count,
                eval_duration: resp.eval_duration,
            }))
        }
        Err(err) => Some(Err(LlmError::Json(err))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn think_tag_splitter_handles_emoji_zwj_and_partial_tags() {
        let mut s = ThinkTagSplitter::new();
        let mut think = String::new();
        let mut vis = String::new();
        let payload = "Halo 😎🔥🚀<think>mikir 🧠⚡📌🇮🇩 👨‍💻</think>Siap ✅<thi";
        for ch in payload.chars() {
            let mut buf = [0u8; 4];
            let chunk = ch.encode_utf8(&mut buf);
            let (t, v) = s.push(chunk);
            think.push_str(&t);
            vis.push_str(&v);
        }
        let (rt, rv) = s.finish();
        think.push_str(&rt);
        vis.push_str(&rv);
        assert_eq!(think, "mikir 🧠⚡📌🇮🇩 👨‍💻");
        assert_eq!(vis, "Halo 😎🔥🚀Siap ✅<thi");
    }

    #[tokio::test]
    async fn chat_stream_preserves_multibyte_emoji_split_across_tcp_chunks() {
        let line = "{\"message\":{\"role\":\"assistant\",\"content\":\"Halo 😎🔥🚀✅🧠⚡📌🇮🇩 👨‍💻!\"},\"done\":true}\n";
        let raw_bytes = line.as_bytes();
        let split_at = raw_bytes
            .windows(4)
            .position(|w| w == "😎".as_bytes())
            .unwrap()
            + 2; // Split right in the middle of the 4-byte emoji!

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let part1 = raw_bytes[..split_at].to_vec();
        let part2 = raw_bytes[split_at..].to_vec();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let headers = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    raw_bytes.len()
                );
                let _ = sock.write_all(headers.as_bytes()).await;
                let _ = sock.write_all(&part1).await;
                let _ = sock.flush().await;
                tokio::time::sleep(Duration::from_millis(20)).await;
                let _ = sock.write_all(&part2).await;
                let _ = sock.flush().await;
            }
        });

        let client = OllamaClient::new(format!("http://{}", addr)).unwrap();
        let req = ChatRequest {
            model: "raksaka-qwen3.5:9b".into(),
            messages: vec![ChatMessage::user("test emoji")],
            stream: true,
            think: None,
            tools: None,
            options: None,
            keep_alive: None,
        };

        let mut rx = client.chat_stream(req, CancellationToken::new()).await.unwrap();
        let mut content = String::new();
        while let Some(item) = rx.recv().await {
            let chunk = item.unwrap();
            if let Some(c) = chunk.content_delta {
                content.push_str(&c);
            }
        }
        assert_eq!(content, "Halo 😎🔥🚀✅🧠⚡📌🇮🇩 👨‍💻!");
        assert!(!content.contains('\u{FFFD}'));
    }

    #[test]
    fn think_tag_splitter_handles_split_chunks() {
        let mut s = ThinkTagSplitter::new();
        let (t1, v1) = s.push("Halo <thi");
        assert_eq!(t1, "");
        assert_eq!(v1, "Halo ");

        let (t2, v2) = s.push("nk>cek dulu</thi");
        assert_eq!(t2, "cek dulu");
        assert_eq!(v2, "");

        let (t3, v3) = s.push("nk>Tuan Damar!");
        assert_eq!(t3, "");
        assert_eq!(v3, "Tuan Damar!");
    }

    async fn spawn_mock_server(response_body: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = sock.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response_body.len(),
                    response_body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });
        format!("http://{}", addr)
    }

    #[tokio::test]
    async fn chat_stream_parses_native_thinking_and_inline_think() {
        let body = concat!(
            "{\"message\":{\"role\":\"assistant\",\"content\":\"\",\"thinking\":\"mikir1 \"},\"done\":false}\n",
            "{\"message\":{\"role\":\"assistant\",\"content\":\"<think>mikir2</think>Halo Tuan Damar\"},\"done\":true,\"eval_count\":20,\"eval_duration\":1000000000}\n"
        ).to_string();
        let url = spawn_mock_server(body).await;
        let client = OllamaClient::new(url).unwrap();

        let req = ChatRequest {
            model: "raksaka-qwen3.5:9b".into(),
            messages: vec![ChatMessage::user("hi")],
            stream: true,
            think: Some(true),
            tools: None,
            options: None,
            keep_alive: None,
        };

        let mut rx = client.chat_stream(req, CancellationToken::new()).await.unwrap();
        let mut thinking = String::new();
        let mut content = String::new();
        let mut tps = None;

        while let Some(item) = rx.recv().await {
            let chunk = item.unwrap();
            if let Some(ref t) = chunk.thinking_delta {
                thinking.push_str(t);
            }
            if let Some(ref c) = chunk.content_delta {
                content.push_str(c);
            }
            if chunk.done {
                tps = chunk.tokens_per_sec();
            }
        }

        assert_eq!(thinking, "mikir1 mikir2");
        assert_eq!(content, "Halo Tuan Damar");
        assert_eq!(tps, Some(20.0));
    }

    #[tokio::test]
    async fn chat_stream_respects_cancellation_token() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let headers = "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nTransfer-Encoding: chunked\r\n\r\n";
                let _ = sock.write_all(headers.as_bytes()).await;
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        });

        let client = OllamaClient::new(format!("http://{}", addr)).unwrap();
        let cancel = CancellationToken::new();
        let req = ChatRequest {
            model: "raksaka-qwen3.5:9b".into(),
            messages: vec![ChatMessage::user("test")],
            stream: true,
            think: None,
            tools: None,
            options: None,
            keep_alive: None,
        };

        let mut rx = client.chat_stream(req, cancel.clone()).await.unwrap();
        cancel.cancel();
        let res = rx.recv().await.unwrap();
        assert!(matches!(res, Err(LlmError::Cancelled)));
    }

    #[tokio::test]
    async fn endpoints_show_create_unload_tags_ps() {
        // /api/show
        let show_url = spawn_mock_server(
            r#"{"capabilities":["completion","vision"],"projector_info":{"arch":"clip"}}"#.into(),
        )
        .await;
        let show_client = OllamaClient::new(show_url).unwrap();
        let show = show_client.show_model("raksaka-qwen3.5:9b").await.unwrap();
        assert!(show.capabilities.contains(&"vision".to_string()));
        assert!(show.projector_info.is_some());

        // /api/create
        let create_url = spawn_mock_server(r#"{"status":"success"}"#.into()).await;
        let create_client = OllamaClient::new(create_url).unwrap();
        let created = create_client
            .create_model(CreateModelRequest {
                model: "raksaka-qwen3.5:9b".into(),
                from: "huihui_ai/qwen3.5-abliterated:9b".into(),
                system: Some("sys".into()),
                parameters: None,
                stream: false,
            })
            .await
            .unwrap();
        assert_eq!(created.status.as_deref(), Some("success"));

        // /api/generate unload (keep_alive: 0)
        let unload_url = spawn_mock_server(r#"{"done":true}"#.into()).await;
        let unload_client = OllamaClient::new(unload_url).unwrap();
        unload_client.unload_model("raksaka-qwen3.5:9b").await.unwrap();

        // /api/tags
        let tags_url = spawn_mock_server(r#"{"models":[{"name":"raksaka-qwen3.5:9b","size":123}]}"#.into()).await;
        let tags_client = OllamaClient::new(tags_url).unwrap();
        let tags = tags_client.list_tags().await.unwrap();
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].name, "raksaka-qwen3.5:9b");

        // /api/ps
        let ps_url = spawn_mock_server(r#"{"models":[{"name":"raksaka-qwen3.5:9b","size_vram":4096}]}"#.into()).await;
        let ps_client = OllamaClient::new(ps_url).unwrap();
        let ps = ps_client.list_ps().await.unwrap();
        assert_eq!(ps.len(), 1);
        assert_eq!(ps[0].size_vram, Some(4096));
    }

    #[test]
    fn chat_request_serializes_openai_style_function_tools() {
        let schema = serde_json::json!({
            "type": "function",
            "function": {
                "name": "read_range",
                "description": "Read lines from a file",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "start_line": { "type": "integer" },
                        "end_line": { "type": "integer" }
                    },
                    "required": ["path", "start_line", "end_line"]
                }
            }
        });
        let req = ChatRequest {
            model: "raksaka-qwen3.5:9b".into(),
            messages: vec![ChatMessage::user("Read Cargo.toml")],
            stream: true,
            think: Some(false),
            tools: Some(vec![schema]),
            options: None,
            keep_alive: None,
        };
        let serialized = serde_json::to_value(&req).unwrap();
        let tools = serialized["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["type"], "function");
        assert_eq!(tools[0]["function"]["name"], "read_range");
    }

    #[tokio::test]
    async fn chat_stream_parses_done_reason_from_ollama_and_openai() {
        let ollama_body = "{\"message\":{\"role\":\"assistant\",\"content\":\"potong\"},\"done\":true,\"done_reason\":\"length\"}\n".to_string();
        let ollama_url = spawn_mock_server(ollama_body).await;
        let client = OllamaClient::new(ollama_url).unwrap();
        let req = ChatRequest {
            model: "gemma-4:12b".into(),
            messages: vec![ChatMessage::user("hi")],
            stream: true,
            think: None,
            tools: None,
            options: Some(ChatOptions {
                num_predict: Some(2048),
                ..Default::default()
            }),
            keep_alive: None,
        };
        let mut rx = client.chat_stream(req, CancellationToken::new()).await.unwrap();
        let mut seen_reason = None;
        while let Some(item) = rx.recv().await {
            let chunk = item.unwrap();
            if chunk.done {
                seen_reason = chunk.done_reason;
            }
        }
        assert_eq!(seen_reason.as_deref(), Some("length"));

        let oai_body = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"},\"finish_reason\":\"length\"}]}\n\n".to_string();
        let oai_url = spawn_mock_server(oai_body).await;
        let oai_req = ChatRequest {
            model: "gemma-4:12b".into(),
            messages: vec![ChatMessage::user("hi")],
            stream: true,
            think: None,
            tools: None,
            options: None,
            keep_alive: None,
        };
        let mut rx2 = chat_stream_openai_compat(&oai_url, oai_req, CancellationToken::new())
            .await
            .unwrap();
        let mut oai_reason = None;
        while let Some(item) = rx2.recv().await {
            let chunk = item.unwrap();
            if chunk.done {
                oai_reason = chunk.done_reason;
            }
        }
        assert_eq!(oai_reason.as_deref(), Some("length"));
    }

    #[tokio::test]
    async fn chat_stream_openai_compat_parses_sse_and_think_tags() {
        let body = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"<think>cek</think>Halo \"},\"finish_reason\":null}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Damar!\"},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n"
        )
        .to_string();
        let url = spawn_mock_server(body).await;
        let req = ChatRequest {
            model: "qwen2.5-coder".into(),
            messages: vec![ChatMessage::user("hi")],
            stream: true,
            think: None,
            tools: None,
            options: None,
            keep_alive: None,
        };

        let mut rx = chat_stream_openai_compat(&url, req, CancellationToken::new())
            .await
            .unwrap();
        let mut thinking = String::new();
        let mut content = String::new();
        while let Some(item) = rx.recv().await {
            let chunk = item.unwrap();
            if let Some(t) = chunk.thinking_delta {
                thinking.push_str(&t);
            }
            if let Some(c) = chunk.content_delta {
                content.push_str(&c);
            }
        }
        assert_eq!(thinking, "cek");
        assert_eq!(content, "Halo Damar!");
    }
}
