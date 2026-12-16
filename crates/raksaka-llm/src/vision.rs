use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;
use std::sync::RwLock;
use thiserror::Error;

use crate::ollama_client::{LlmError, OllamaClient, ShowModelResponse};

pub const MAX_VISION_EDGE_PX: u32 = 1024;
pub const MAX_THUMBNAIL_EDGE_PX: u32 = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelVisionInfo {
    pub model: String,
    pub supports_vision: bool,
    pub reason: String,
}

impl ModelVisionInfo {
    pub fn from_show_response(model: impl Into<String>, resp: &ShowModelResponse) -> Self {
        let model = model.into();
        let has_cap = resp
            .capabilities
            .iter()
            .any(|c| c.eq_ignore_ascii_case("vision"));
        let has_projector = resp
            .projector_info
            .as_ref()
            .is_some_and(|v| !v.is_null());
        let has_model_info_vision = resp
            .model_info
            .as_ref()
            .and_then(|v| v.as_object())
            .is_some_and(|obj| {
                obj.keys().any(|k| {
                    let lower = k.to_ascii_lowercase();
                    lower.contains("vision") || lower.contains("mmproj")
                })
            });

        let supports_vision = has_cap || has_projector || has_model_info_vision;
        let reason = if has_cap {
            "capabilities contains 'vision'".to_string()
        } else if has_projector {
            "projector_info present".to_string()
        } else if has_model_info_vision {
            "model_info contains vision/mmproj metadata".to_string()
        } else {
            "vision capability/projector tidak ditemukan".to_string()
        };

        Self {
            model,
            supports_vision,
            reason,
        }
    }
}

#[derive(Debug, Default)]
pub struct VisionCapabilityCache {
    entries: RwLock<HashMap<String, ModelVisionInfo>>,
}

impl VisionCapabilityCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_cached(&self, model: &str) -> Option<ModelVisionInfo> {
        self.entries.read().ok()?.get(model).cloned()
    }

    pub fn insert(&self, info: ModelVisionInfo) {
        if let Ok(mut guard) = self.entries.write() {
            guard.insert(info.model.clone(), info);
        }
    }

    /// Probe `/api/show` once per model per session and cache the result.
    pub async fn probe_capability(
        &self,
        client: &OllamaClient,
        model: &str,
    ) -> Result<ModelVisionInfo, LlmError> {
        if let Some(cached) = self.get_cached(model) {
            return Ok(cached);
        }
        let show = client.show_model(model).await?;
        let info = ModelVisionInfo::from_show_response(model, &show);
        self.insert(info.clone());
        Ok(info)
    }
}

#[derive(Debug, Error)]
pub enum VisionPrepareError {
    #[error("Capability probe failed: {0}")]
    ProbeFailed(#[from] LlmError),

    #[error("{log_line}")]
    UnsupportedModel {
        model: String,
        filename: String,
        log_line: String,
    },

    #[error("Failed to read image file: {0}")]
    Io(#[from] std::io::Error),

    #[error("Failed to decode or encode image: {0}")]
    Image(#[from] image::ImageError),
}

#[derive(Debug)]
pub struct PreparedVisionImage {
    pub base64_payload: String,
    pub thumbnail_png: Vec<u8>,
    pub orig_width: u32,
    pub orig_height: u32,
    pub resized_width: u32,
    pub resized_height: u32,
    pub thumb_width: u32,
    pub thumb_height: u32,
}

impl PreparedVisionImage {
    /// Take ownership of the base64 payload and leave an empty string behind so it can be dropped immediately after request construction.
    pub fn take_payload(&mut self) -> String {
        std::mem::take(&mut self.base64_payload)
    }
}

pub fn format_vision_warn_log(model: &str, filename: &str) -> String {
    format!(
        "[WARN][VISION] Model '{}' tidak mendukung input gambar (vision capability/projector tidak ditemukan). Lampiran '{}' dibatalkan.",
        model, filename
    )
}

/// Pre-flight probe `/api/show` (cached), abort with 0 bytes sent + `[WARN][VISION]` if unsupported,
/// otherwise decode, resize longest edge `<= 1024px`, build `<= 256px` UI thumbnail, and encode base64 on demand.
pub async fn prepare_image_for_model(
    client: &OllamaClient,
    cache: &VisionCapabilityCache,
    model: &str,
    image_bytes: &[u8],
    filename: &str,
) -> Result<PreparedVisionImage, VisionPrepareError> {
    let info = cache.probe_capability(client, model).await?;
    if !info.supports_vision {
        let log_line = format_vision_warn_log(model, filename);
        tracing::warn!(target: "raksaka::vision", model = %model, filename = %filename, "{}", log_line);
        return Err(VisionPrepareError::UnsupportedModel {
            model: model.to_string(),
            filename: filename.to_string(),
            log_line,
        });
    }

    let decoded = image::load_from_memory(image_bytes)?;
    let orig_width = decoded.width();
    let orig_height = decoded.height();

    let resized = downscale_if_needed(&decoded, MAX_VISION_EDGE_PX);
    let resized_width = resized.width();
    let resized_height = resized.height();

    // Build small <= 256px thumbnail for UI preview
    let thumb = downscale_if_needed(&resized, MAX_THUMBNAIL_EDGE_PX);
    let thumb_width = thumb.width();
    let thumb_height = thumb.height();

    // Drop full decoded image immediately before encoding
    drop(decoded);

    let mut thumb_buf = Cursor::new(Vec::new());
    thumb.write_to(&mut thumb_buf, ImageFormat::Png)?;
    let thumbnail_png = thumb_buf.into_inner();
    drop(thumb);

    let mut payload_buf = Cursor::new(Vec::new());
    resized.write_to(&mut payload_buf, ImageFormat::Png)?;
    drop(resized);

    let raw_encoded = payload_buf.into_inner();
    let base64_payload = BASE64.encode(&raw_encoded);
    drop(raw_encoded);

    Ok(PreparedVisionImage {
        base64_payload,
        thumbnail_png,
        orig_width,
        orig_height,
        resized_width,
        resized_height,
        thumb_width,
        thumb_height,
    })
}

pub async fn prepare_image_from_path(
    client: &OllamaClient,
    cache: &VisionCapabilityCache,
    model: &str,
    path: &Path,
) -> Result<PreparedVisionImage, VisionPrepareError> {
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("image");

    // Pre-flight probe BEFORE even reading file bytes from disk!
    let info = cache.probe_capability(client, model).await?;
    if !info.supports_vision {
        let log_line = format_vision_warn_log(model, filename);
        tracing::warn!(target: "raksaka::vision", model = %model, filename = %filename, "{}", log_line);
        return Err(VisionPrepareError::UnsupportedModel {
            model: model.to_string(),
            filename: filename.to_string(),
            log_line,
        });
    }

    let bytes = std::fs::read(path)?;
    prepare_image_for_model(client, cache, model, &bytes, filename).await
}

fn downscale_if_needed(img: &DynamicImage, max_edge: u32) -> DynamicImage {
    let w = img.width();
    let h = img.height();
    let longest = w.max(h);
    if longest <= max_edge {
        return img.clone();
    }
    let scale = max_edge as f64 / longest as f64;
    let new_w = ((w as f64) * scale).round().max(1.0) as u32;
    let new_h = ((h as f64) * scale).round().max(1.0) as u32;
    img.resize_exact(new_w, new_h, FilterType::Triangle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn make_png_bytes(w: u32, h: u32) -> Vec<u8> {
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(w, h, Rgba([120, 180, 240, 255]));
        let mut cursor = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img)
            .write_to(&mut cursor, ImageFormat::Png)
            .unwrap();
        cursor.into_inner()
    }

    async fn spawn_show_server(body: String) -> String {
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

    #[tokio::test]
    async fn aborts_and_logs_warn_vision_when_model_lacks_vision() {
        let url = spawn_show_server(r#"{"capabilities":["completion"]}"#.into()).await;
        let client = OllamaClient::new(url).unwrap();
        let cache = VisionCapabilityCache::new();
        let png = make_png_bytes(100, 100);

        let err = prepare_image_for_model(&client, &cache, "llama3:8b", &png, "screen.png")
            .await
            .unwrap_err();

        match err {
            VisionPrepareError::UnsupportedModel {
                model,
                filename,
                log_line,
            } => {
                assert_eq!(model, "llama3:8b");
                assert_eq!(filename, "screen.png");
                assert!(log_line.starts_with("[WARN][VISION]"));
                assert!(log_line.contains("llama3:8b"));
                assert!(log_line.contains("screen.png"));
            }
            other => panic!("Unexpected error: {:?}", other),
        }

        // Cached on second call
        let cached = cache.get_cached("llama3:8b").unwrap();
        assert!(!cached.supports_vision);
    }

    #[tokio::test]
    async fn resizes_4k_image_to_1024_and_256_thumbnail() {
        let url = spawn_show_server(
            r#"{"capabilities":["completion","vision"],"projector_info":{"arch":"qwen2vl"}}"#.into(),
        )
        .await;
        let client = OllamaClient::new(url).unwrap();
        let cache = VisionCapabilityCache::new();
        let png_4k = make_png_bytes(3840, 2160);

        let mut prepared = prepare_image_for_model(
            &client,
            &cache,
            "raksaka-qwen3.5:9b",
            &png_4k,
            "4k.png",
        )
        .await
        .unwrap();

        assert_eq!(prepared.orig_width, 3840);
        assert_eq!(prepared.orig_height, 2160);
        assert_eq!(prepared.resized_width, 1024);
        assert_eq!(prepared.resized_height, 576);
        assert!(prepared.thumb_width <= 256);
        assert!(prepared.thumb_height <= 256);
        assert!(!prepared.thumbnail_png.is_empty());

        let payload = prepared.take_payload();
        assert!(!payload.is_empty());
        assert!(prepared.base64_payload.is_empty());
    }
}
