use std::time::Instant;

#[allow(dead_code)]
const OPEN_TAG: &str = "<think>";
#[allow(dead_code)]
const CLOSE_TAG: &str = "</think>";

/// Visibility state for thinking blocks: global session default + per-message override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ThinkVisibility {
    pub global_visible: bool,
    pub per_message_override: Option<bool>,
}

impl ThinkVisibility {
    pub fn new(global_visible: bool) -> Self {
        Self {
            global_visible,
            per_message_override: None,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.per_message_override.unwrap_or(self.global_visible)
    }

    pub fn toggle_message(&mut self) {
        let next = !self.is_visible();
        self.per_message_override = Some(next);
    }

    pub fn set_global(&mut self, visible: bool) {
        self.global_visible = visible;
    }
}

/// Dual-source thinking stream interceptor:
/// 1) Native Ollama `message.thinking` field (`feed_thinking`)
/// 2) Inline `<think>...</think>` tags inside `message.content` (`feed_content`)
#[derive(Debug)]
pub struct ThinkStreamInterceptor {
    thinking_text: String,
    elapsed_ms: u64,
    token_count: u32,
    started_at: Option<Instant>,
    in_think_tag: bool,
    pending_tag_buf: String,
}

impl Default for ThinkStreamInterceptor {
    fn default() -> Self {
        Self::new()
    }
}

impl ThinkStreamInterceptor {
    pub fn new() -> Self {
        Self {
            thinking_text: String::new(),
            elapsed_ms: 0,
            token_count: 0,
            started_at: None,
            in_think_tag: false,
            pending_tag_buf: String::new(),
        }
    }

    /// Feed a delta from Ollama's native `message.thinking` field.
    pub fn feed_thinking(
        &mut self,
        delta: &str,
        elapsed_ms: Option<u64>,
        token_count: Option<u32>,
    ) {
        if delta.is_empty() && elapsed_ms.is_none() && token_count.is_none() {
            return;
        }
        let now = Instant::now();
        let start = *self.started_at.get_or_insert(now);
        self.thinking_text.push_str(delta);

        self.elapsed_ms = elapsed_ms.unwrap_or_else(|| start.elapsed().as_millis() as u64);
        self.token_count = token_count.unwrap_or_else(|| estimate_tokens(&self.thinking_text));
    }

    /// Feed a delta from `message.content`, extracting any `<think>...</think>` blocks
    /// (even when tags are split across chunks) and returning only the visible answer text.
    #[allow(dead_code)]
    pub fn feed_content(&mut self, delta: &str) -> String {
        if delta.is_empty() {
            return String::new();
        }
        self.pending_tag_buf.push_str(delta);
        let mut answer_out = String::new();

        loop {
            if self.in_think_tag {
                if let Some(pos) = self.pending_tag_buf.find(CLOSE_TAG) {
                    let think_part = self.pending_tag_buf[..pos].to_string();
                    self.append_inline_thinking(&think_part);
                    let rest = self.pending_tag_buf[pos + CLOSE_TAG.len()..].to_string();
                    self.pending_tag_buf = rest;
                    self.in_think_tag = false;
                } else {
                    let keep = trailing_partial_match(&self.pending_tag_buf, CLOSE_TAG);
                    let emit_len = self.pending_tag_buf.len() - keep;
                    if emit_len > 0 {
                        let think_part = self.pending_tag_buf[..emit_len].to_string();
                        self.append_inline_thinking(&think_part);
                        self.pending_tag_buf.drain(..emit_len);
                    }
                    break;
                }
            } else if let Some(pos) = self.pending_tag_buf.find(OPEN_TAG) {
                if pos > 0 {
                    answer_out.push_str(&self.pending_tag_buf[..pos]);
                }
                let rest = self.pending_tag_buf[pos + OPEN_TAG.len()..].to_string();
                self.pending_tag_buf = rest;
                self.in_think_tag = true;
                if self.started_at.is_none() {
                    self.started_at = Some(Instant::now());
                }
            } else {
                let keep = trailing_partial_match(&self.pending_tag_buf, OPEN_TAG);
                let emit_len = self.pending_tag_buf.len() - keep;
                if emit_len > 0 {
                    answer_out.push_str(&self.pending_tag_buf[..emit_len]);
                    self.pending_tag_buf.drain(..emit_len);
                }
                break;
            }
        }

        answer_out
    }

    /// Flush any remaining buffered text when the stream ends.
    pub fn finish(&mut self) -> String {
        if self.pending_tag_buf.is_empty() {
            return String::new();
        }
        let leftover = std::mem::take(&mut self.pending_tag_buf);
        if self.in_think_tag {
            self.append_inline_thinking(&leftover);
            self.in_think_tag = false;
            String::new()
        } else {
            leftover
        }
    }

    pub fn has_thinking(&self) -> bool {
        !self.thinking_text.trim().is_empty()
    }

    pub fn thinking_text(&self) -> &str {
        &self.thinking_text
    }

    #[allow(dead_code)]
    pub fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms
    }

    #[allow(dead_code)]
    pub fn token_count(&self) -> u32 {
        self.token_count
    }

    /// Format the collapsed/expanded pill label per PRD FR-02.2.
    #[allow(dead_code)]
    pub fn pill_label(&self, visible: bool) -> String {
        let secs = self.elapsed_ms as f64 / 1000.0;
        if visible {
            format!(
                "▾ Proses Berpikir ({:.1} dtk · {} token) — [Sembunyikan]",
                secs, self.token_count
            )
        } else {
            format!(
                "▸ Proses Berpikir disembunyikan ({:.1} dtk · {} token) — [Tampilkan]",
                secs, self.token_count
            )
        }
    }

    fn append_inline_thinking(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let now = Instant::now();
        let start = *self.started_at.get_or_insert(now);
        self.thinking_text.push_str(text);
        self.elapsed_ms = start.elapsed().as_millis() as u64;
        self.token_count = estimate_tokens(&self.thinking_text);
    }
}

fn estimate_tokens(text: &str) -> u32 {
    if text.is_empty() {
        return 0;
    }
    let words = text.split_whitespace().count() as u32;
    let chars_est = (text.chars().count() as u32).div_ceil(4);
    words.max(chars_est)
}

/// Returns the byte length of the longest suffix of `haystack` that is a strict prefix of `tag`.
#[allow(dead_code)]
fn trailing_partial_match(haystack: &str, tag: &str) -> usize {
    let max_check = (tag.len() - 1).min(haystack.len());
    for len in (1..=max_check).rev() {
        if haystack.is_char_boundary(haystack.len() - len)
            && haystack.ends_with(&tag[..len])
        {
            return len;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_native_message_thinking_and_pill() {
        let mut interceptor = ThinkStreamInterceptor::new();
        assert!(!interceptor.has_thinking());

        interceptor.feed_thinking("Memeriksa struktur workspace...", Some(1400), Some(42));
        assert!(interceptor.has_thinking());
        assert_eq!(interceptor.elapsed_ms(), 1400);
        assert_eq!(interceptor.token_count(), 42);

        assert_eq!(
            interceptor.pill_label(false),
            "▸ Proses Berpikir disembunyikan (1.4 dtk · 42 token) — [Tampilkan]"
        );
        assert_eq!(
            interceptor.pill_label(true),
            "▾ Proses Berpikir (1.4 dtk · 42 token) — [Sembunyikan]"
        );
    }

    #[test]
    fn test_inline_think_tags_split_across_chunks() {
        let mut interceptor = ThinkStreamInterceptor::new();
        let mut answer = String::new();

        let chunks = [
            "SKILL YANG ",
            "DIPAKAI: Direct\n\n<thi",
            "nk>Analisis ",
            "mendalam dulu.</thi",
            "nk>Halo ",
            "Tuan Damar!",
        ];

        for c in chunks {
            answer.push_str(&interceptor.feed_content(c));
        }
        answer.push_str(&interceptor.finish());

        assert_eq!(answer, "SKILL YANG DIPAKAI: Direct\n\nHalo Tuan Damar!");
        assert_eq!(interceptor.thinking_text(), "Analisis mendalam dulu.");
        assert!(interceptor.token_count() >= 3);
    }

    #[test]
    fn test_false_partial_tag_is_flushed_to_answer() {
        let mut interceptor = ThinkStreamInterceptor::new();
        let mut answer = String::new();

        answer.push_str(&interceptor.feed_content("x < 5 and a <th"));
        answer.push_str(&interceptor.feed_content("an b"));
        answer.push_str(&interceptor.finish());

        assert_eq!(answer, "x < 5 and a <than b");
        assert!(!interceptor.has_thinking());
    }

    #[test]
    fn test_visibility_global_and_per_message_toggle() {
        let mut vis = ThinkVisibility::new(false);
        assert!(!vis.is_visible());

        vis.toggle_message();
        assert!(vis.is_visible());

        vis.toggle_message();
        assert!(!vis.is_visible());

        let mut vis_default_false = ThinkVisibility::new(false);
        vis_default_false.set_global(true);
        assert!(vis_default_false.is_visible());
        vis_default_false.toggle_message();
        assert!(!vis_default_false.is_visible());
    }

    #[test]
    fn test_emoji_and_zwj_unicode_never_panics() {
        let mut interceptor = ThinkStreamInterceptor::new();
        let stream = "SKILL YANG DIPAKAI: Direct\n\n<think>🧠 Menganalisis 😎🔥🚀👨‍💻🇮🇩</think>Halo ✅⚡📌!";
        let mut answer = String::new();
        for ch in stream.chars() {
            let mut buf = [0u8; 4];
            answer.push_str(&interceptor.feed_content(ch.encode_utf8(&mut buf)));
        }
        answer.push_str(&interceptor.finish());
        assert_eq!(answer, "SKILL YANG DIPAKAI: Direct\n\nHalo ✅⚡📌!");
        assert_eq!(interceptor.thinking_text(), "🧠 Menganalisis 😎🔥🚀👨‍💻🇮🇩");
    }
}
