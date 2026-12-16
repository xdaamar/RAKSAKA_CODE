use regex::Regex;
use reqwest::{Client, Method};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::Duration;
use thiserror::Error;

const MAX_BODY_BYTES: usize = 2 * 1024 * 1024; // 2 MB cap to stay well under 5 MB RAM

#[derive(Debug, Error)]
pub enum WebTier1Error {
    #[error("HTTP method '{0}' is not supported by Tier-1 (use GET or HEAD)")]
    UnsupportedMethod(String),
    #[error("HTTP request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("Response body exceeded 2 MB Tier-1 limit")]
    BodyTooLarge,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SecurityHeaders {
    pub csp: Option<String>,
    pub hsts: Option<String>,
    pub cors_allow_origin: Option<String>,
    pub cors_allow_methods: Option<String>,
    pub x_frame_options: Option<String>,
    pub x_content_type_options: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebTier1Response {
    pub status: u16,
    pub final_url: String,
    pub content_type: Option<String>,
    pub security_headers: SecurityHeaders,
    pub headers: BTreeMap<String, String>,
    pub body_text: String,
    pub is_json: bool,
}

pub struct WebTier1Client {
    client: Client,
}

impl Default for WebTier1Client {
    fn default() -> Self {
        Self::new()
    }
}

impl WebTier1Client {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent("RaksakaCode-Tier1/0.1")
            .build()
            .expect("reqwest client build");
        Self { client }
    }

    pub async fn fetch(
        &self,
        method: &str,
        url: &str,
    ) -> Result<WebTier1Response, WebTier1Error> {
        let parsed_method = match method.trim().to_ascii_uppercase().as_str() {
            "GET" => Method::GET,
            "HEAD" => Method::HEAD,
            other => return Err(WebTier1Error::UnsupportedMethod(other.to_string())),
        };

        let resp = self.client.request(parsed_method.clone(), url).send().await?;
        let status = resp.status().as_u16();
        let final_url = resp.url().to_string();

        let mut headers = BTreeMap::new();
        for (k, v) in resp.headers() {
            if let Ok(val) = v.to_str() {
                headers.insert(k.as_str().to_ascii_lowercase(), val.to_string());
            }
        }

        let security_headers = SecurityHeaders {
            csp: headers.get("content-security-policy").cloned(),
            hsts: headers.get("strict-transport-security").cloned(),
            cors_allow_origin: headers.get("access-control-allow-origin").cloned(),
            cors_allow_methods: headers.get("access-control-allow-methods").cloned(),
            x_frame_options: headers.get("x-frame-options").cloned(),
            x_content_type_options: headers.get("x-content-type-options").cloned(),
        };

        let content_type = headers.get("content-type").cloned();
        if parsed_method == Method::HEAD {
            return Ok(WebTier1Response {
                status,
                final_url,
                content_type,
                security_headers,
                headers,
                body_text: String::new(),
                is_json: false,
            });
        }

        if let Some(len) = resp.content_length() {
            if len as usize > MAX_BODY_BYTES {
                return Err(WebTier1Error::BodyTooLarge);
            }
        }

        let bytes = resp.bytes().await?;
        if bytes.len() > MAX_BODY_BYTES {
            return Err(WebTier1Error::BodyTooLarge);
        }

        let raw = String::from_utf8_lossy(&bytes);
        let is_json = content_type
            .as_deref()
            .map(|ct| ct.to_ascii_lowercase().contains("json"))
            .unwrap_or(false);
        let is_html = content_type
            .as_deref()
            .map(|ct| ct.to_ascii_lowercase().contains("html"))
            .unwrap_or_else(|| raw.trim_start().starts_with('<'));

        let body_text = if is_json {
            match serde_json::from_str::<serde_json::Value>(&raw) {
                Ok(val) => serde_json::to_string_pretty(&val).unwrap_or_else(|_| raw.into_owned()),
                Err(_) => raw.into_owned(),
            }
        } else if is_html {
            html_to_clean_text(&raw)
        } else {
            raw.into_owned()
        };

        Ok(WebTier1Response {
            status,
            final_url,
            content_type,
            security_headers,
            headers,
            body_text,
            is_json,
        })
    }
}

/// Convert HTML into clean, token-efficient plain text without heavy DOM dependencies.
pub fn html_to_clean_text(html: &str) -> String {
    static SCRIPT_RE: OnceLock<Regex> = OnceLock::new();
    static STYLE_RE: OnceLock<Regex> = OnceLock::new();
    static TAG_RE: OnceLock<Regex> = OnceLock::new();
    static WS_RE: OnceLock<Regex> = OnceLock::new();

    let script_re = SCRIPT_RE.get_or_init(|| {
        Regex::new(r"(?is)<script\b[^>]*>.*?</script>|<style\b[^>]*>.*?</style>|<noscript\b[^>]*>.*?</noscript>").unwrap()
    });
    let style_re = STYLE_RE.get_or_init(|| Regex::new(r"(?is)<!--.*?-->").unwrap());
    let tag_re = TAG_RE.get_or_init(|| Regex::new(r"(?s)<[^>]+>").unwrap());
    let ws_re = WS_RE.get_or_init(|| Regex::new(r"[ \t]+").unwrap());

    let no_scripts = script_re.replace_all(html, " ");
    let no_comments = style_re.replace_all(&no_scripts, " ");
    let no_tags = tag_re.replace_all(&no_comments, "\n");
    let decoded = decode_basic_entities(&no_tags);

    let mut lines = Vec::new();
    for line in decoded.lines() {
        let collapsed = ws_re.replace_all(line.trim(), " ");
        if !collapsed.is_empty() {
            lines.push(collapsed.into_owned());
        }
    }
    lines.join("\n")
}

fn decode_basic_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_clean_text_from_html() {
        let html = r#"
        <html>
          <head>
            <title>Raksaka Docs</title>
            <style>body { color: #fff; }</style>
            <script>console.log("secret");</script>
          </head>
          <body>
            <h1>Hello &amp; Welcome</h1>
            <p>Fast   Rust   Engine &lt;v1.0&gt;</p>
          </body>
        </html>
        "#;
        let text = html_to_clean_text(html);
        assert!(text.contains("Raksaka Docs"));
        assert!(text.contains("Hello & Welcome"));
        assert!(text.contains("Fast Rust Engine <v1.0>"));
        assert!(!text.contains("console.log"));
        assert!(!text.contains("color: #fff"));
    }

    #[tokio::test]
    async fn rejects_unsupported_http_methods() {
        let client = WebTier1Client::new();
        let err = client.fetch("POST", "http://127.0.0.1:9999").await.unwrap_err();
        assert!(matches!(err, WebTier1Error::UnsupportedMethod(_)));
    }
}
