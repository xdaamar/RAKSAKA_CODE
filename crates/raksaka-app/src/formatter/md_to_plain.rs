use raksaka_core::events::FormattedDelta;

/// 64-byte lookahead streaming formatter that converts Markdown into Clean Plaintext
/// and isolated code blocks without raw Markdown symbol flicker.
#[derive(Debug)]
pub struct MdToPlainStreamFormatter {
    buffer: String,
    in_code_block: bool,
    code_accum: String,
}

impl Default for MdToPlainStreamFormatter {
    fn default() -> Self {
        Self::new()
    }
}

impl MdToPlainStreamFormatter {
    pub const LOOKAHEAD_BYTES: usize = 64;

    pub fn new() -> Self {
        Self {
            buffer: String::new(),
            in_code_block: false,
            code_accum: String::new(),
        }
    }

    /// Push a streaming delta chunk and emit all safe `FormattedDelta` items.
    pub fn push_chunk(&mut self, chunk: &str) -> Vec<FormattedDelta> {
        if chunk.is_empty() {
            return Vec::new();
        }
        self.buffer.push_str(chunk);
        self.drain_available(false)
    }

    /// Flush all remaining buffered content at the end of a stream.
    pub fn finish(&mut self) -> Vec<FormattedDelta> {
        let mut out = self.drain_available(true);
        if self.in_code_block {
            let full_raw_code = std::mem::take(&mut self.code_accum);
            self.in_code_block = false;
            out.push(FormattedDelta::CodeBlockEnd { full_raw_code });
        }
        out
    }

    fn drain_available(&mut self, finishing: bool) -> Vec<FormattedDelta> {
        let mut out = Vec::new();

        loop {
            if self.buffer.is_empty() {
                break;
            }

            if self.in_code_block {
                if let Some(nl) = self.buffer.find('\n') {
                    let line_raw = self.buffer[..nl].trim_end_matches('\r').to_string();
                    self.buffer.drain(..=nl);

                    if line_raw.trim().starts_with("```") {
                        self.in_code_block = false;
                        let full_raw_code = std::mem::take(&mut self.code_accum);
                        out.push(FormattedDelta::CodeBlockEnd { full_raw_code });
                    } else {
                        if !self.code_accum.is_empty() {
                            self.code_accum.push('\n');
                        }
                        self.code_accum.push_str(&line_raw);
                        out.push(FormattedDelta::CodeBlockLine(line_raw));
                    }
                    continue;
                }

                if finishing {
                    let line_raw = std::mem::take(&mut self.buffer);
                    let line_clean = line_raw.trim_end_matches('\r').to_string();
                    if line_clean.trim().starts_with("```") {
                        self.in_code_block = false;
                        let full_raw_code = std::mem::take(&mut self.code_accum);
                        out.push(FormattedDelta::CodeBlockEnd { full_raw_code });
                    } else {
                        if !self.code_accum.is_empty() {
                            self.code_accum.push('\n');
                        }
                        self.code_accum.push_str(&line_clean);
                        out.push(FormattedDelta::CodeBlockLine(line_clean));
                    }
                    continue;
                }

                break;
            }

            // Outside code block: enforce 64-byte lookahead unless finishing.
            if !finishing && self.buffer.len() <= Self::LOOKAHEAD_BYTES {
                break;
            }

            if let Some(nl) = self.buffer.find('\n') {
                let remaining_after_nl = self.buffer.len() - (nl + 1);
                if !finishing && remaining_after_nl < Self::LOOKAHEAD_BYTES {
                    // Hold back until enough lookahead bytes arrive, unless the line itself is large.
                    if self.buffer.len() <= Self::LOOKAHEAD_BYTES * 2 {
                        break;
                    }
                }
                let line = self.buffer[..nl].trim_end_matches('\r').to_string();
                self.buffer.drain(..=nl);
                self.process_line(&line, true, &mut out);
            } else if finishing {
                let line = std::mem::take(&mut self.buffer);
                let line = line.trim_end_matches('\r').to_string();
                self.process_line(&line, false, &mut out);
            } else if self.buffer.len() > Self::LOOKAHEAD_BYTES * 2
                && !self.buffer.trim_start().starts_with('#')
                && !self.buffer.trim_start().starts_with('|')
                && !self.buffer.trim_start().starts_with("```")
                && !self.buffer.trim_start().starts_with("- ")
                && !self.buffer.trim_start().starts_with("* ")
            {
                // Long prose line without '\n' yet: flush safe prefix leaving >= 64 bytes lookahead.
                let mut safe_end = self.buffer.len() - Self::LOOKAHEAD_BYTES;
                while safe_end > 0 && !self.buffer.is_char_boundary(safe_end) {
                    safe_end -= 1;
                }
                let split_at = self.buffer[..safe_end]
                    .rfind(|c: char| c.is_ascii_whitespace())
                    .map(|idx| idx + 1)
                    .unwrap_or(safe_end);
                if split_at == 0 {
                    break;
                }
                let prefix = self.buffer[..split_at].to_string();
                self.buffer.drain(..split_at);
                let clean = clean_inline_markdown(&prefix);
                if !clean.is_empty() {
                    out.push(FormattedDelta::PlainText(clean));
                }
            } else {
                // Single line without newline yet; keep 64 bytes lookahead.
                break;
            }
        }

        out
    }

    fn process_line(&mut self, line: &str, had_newline: bool, out: &mut Vec<FormattedDelta>) {
        let trimmed = line.trim();

        // Fenced code block start: ```lang
        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.trim().to_string();
            self.in_code_block = true;
            self.code_accum.clear();
            out.push(FormattedDelta::CodeBlockStart { lang });
            return;
        }

        if trimmed.is_empty() {
            if had_newline {
                out.push(FormattedDelta::PlainText("\n".to_string()));
            }
            return;
        }

        // Headings: # / ## / ### / ####
        if let Some(heading) = parse_heading(trimmed) {
            out.push(FormattedDelta::Heading(clean_inline_markdown(heading)));
            return;
        }

        // Markdown table separator row: |---|---| or | :---: | ---: |
        if is_table_separator(trimmed) {
            return;
        }

        // Markdown table data row: | a | b |
        if trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.len() >= 2 {
            let cells: Vec<String> = trimmed[1..trimmed.len() - 1]
                .split('|')
                .map(|c| clean_inline_markdown(c.trim()))
                .filter(|c| !c.is_empty())
                .collect();
            if !cells.is_empty() {
                out.push(FormattedDelta::BulletItem(format!(
                    "  • {}",
                    cells.join("   ")
                )));
            }
            return;
        }

        // Bullet list items: `- item` or `* item` (supporting indentation)
        let indent_trimmed = line.trim_start();
        if let Some(item) = indent_trimmed
            .strip_prefix("- ")
            .or_else(|| indent_trimmed.strip_prefix("* "))
        {
            let clean = clean_inline_markdown(item.trim_start());
            out.push(FormattedDelta::BulletItem(format!("  • {clean}")));
            return;
        }

        // Regular prose line
        let mut clean = clean_inline_markdown(line);
        if had_newline {
            clean.push('\n');
        }
        out.push(FormattedDelta::PlainText(clean));
    }
}

fn parse_heading(trimmed: &str) -> Option<&str> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = &trimmed[hashes..];
        if rest.starts_with(' ') {
            return Some(rest.trim());
        }
    }
    None
}

fn is_table_separator(trimmed: &str) -> bool {
    if !trimmed.contains('|') || !trimmed.contains('-') {
        return false;
    }
    trimmed
        .chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// Strip inline Markdown (`[Label](url)`, `**bold**`, `__underline__`, `*italic*`, `` `code` ``)
/// into clean plaintext.
pub fn clean_inline_markdown(input: &str) -> String {
    let links_resolved = replace_markdown_links(input);
    let no_bold_star = strip_paired_delimiter(&links_resolved, "**");
    let no_bold_under = strip_paired_delimiter(&no_bold_star, "__");
    let no_inline_code = strip_paired_delimiter(&no_bold_under, "`");
    strip_single_asterisk_italic(&no_inline_code)
}

fn replace_markdown_links(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(open_bracket) = rest.find('[') {
        out.push_str(&rest[..open_bracket]);
        let after_open = &rest[open_bracket + 1..];
        if let Some(close_bracket) = after_open.find("](") {
            let label = &after_open[..close_bracket];
            let after_paren = &after_open[close_bracket + 2..];
            if let Some(close_paren) = after_paren.find(')') {
                let url = &after_paren[..close_paren];
                out.push_str(label);
                out.push_str(" (");
                out.push_str(url);
                out.push(')');
                rest = &after_paren[close_paren + 1..];
                continue;
            }
        }
        out.push('[');
        rest = after_open;
    }
    out.push_str(rest);
    out
}

fn strip_paired_delimiter(input: &str, delim: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(start) = rest.find(delim) {
        out.push_str(&rest[..start]);
        let after_start = &rest[start + delim.len()..];
        if let Some(end) = after_start.find(delim) {
            out.push_str(&after_start[..end]);
            rest = &after_start[end + delim.len()..];
        } else {
            out.push_str(delim);
            rest = after_start;
            break;
        }
    }
    out.push_str(rest);
    out
}

fn strip_single_asterisk_italic(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'*' {
            // Only treat as italic opener if next char is non-whitespace.
            if i + 1 < bytes.len() && !bytes[i + 1].is_ascii_whitespace() {
                if let Some(rel_end) = input[i + 1..].find('*') {
                    let end = i + 1 + rel_end;
                    if end > i + 1 && !bytes[end - 1].is_ascii_whitespace() {
                        out.push_str(&input[i + 1..end]);
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_headings_bullets_links_and_inline_formatting() {
        let mut fmt = MdToPlainStreamFormatter::new();
        let md = "### Ringkasan Audit\n\nIni **penting**, *miring*, __tebal__, dan `cargo check`.\n- Cek [Dokumentasi](https://example.com/docs)\n* Item kedua\n";

        let mut deltas = Vec::new();
        for chunk in md.as_bytes().chunks(7) {
            deltas.extend(fmt.push_chunk(std::str::from_utf8(chunk).unwrap()));
        }
        deltas.extend(fmt.finish());

        assert!(matches!(deltas[0], FormattedDelta::Heading(ref s) if s == "Ringkasan Audit"));
        assert!(deltas.iter().any(|d| matches!(d, FormattedDelta::PlainText(s) if s.contains("Ini penting, miring, tebal, dan cargo check."))));
        assert!(deltas.iter().any(|d| matches!(d, FormattedDelta::BulletItem(s) if s == "  • Cek Dokumentasi (https://example.com/docs)")));
        assert!(deltas.iter().any(|d| matches!(d, FormattedDelta::BulletItem(s) if s == "  • Item kedua")));

        // Verify zero raw markdown symbols leaked into prose
        for d in &deltas {
            if let FormattedDelta::PlainText(s) | FormattedDelta::Heading(s) | FormattedDelta::BulletItem(s) = d {
                assert!(!s.contains("**"), "leaked bold in: {s}");
                assert!(!s.contains("###"), "leaked heading in: {s}");
                assert!(!s.contains('`'), "leaked backtick in: {s}");
            }
        }
    }

    #[test]
    fn test_code_block_preserves_exact_indentation() {
        let mut fmt = MdToPlainStreamFormatter::new();
        let md = "Contoh:\n```rust\nfn main() {\n    let x = 42;\n        println!(\"{x}\");\n}\n```\nSelesai.";

        let mut deltas = fmt.push_chunk(md);
        deltas.extend(fmt.finish());

        let start = deltas.iter().find_map(|d| match d {
            FormattedDelta::CodeBlockStart { lang } => Some(lang.clone()),
            _ => None,
        });
        assert_eq!(start.as_deref(), Some("rust"));

        let end = deltas.iter().find_map(|d| match d {
            FormattedDelta::CodeBlockEnd { full_raw_code } => Some(full_raw_code.clone()),
            _ => None,
        });
        assert_eq!(
            end.as_deref(),
            Some("fn main() {\n    let x = 42;\n        println!(\"{x}\");\n}")
        );
    }

    #[test]
    fn test_markdown_table_strips_raw_pipes_and_separator() {
        let mut fmt = MdToPlainStreamFormatter::new();
        let md = "| Skill | Status |\n| :--- | :--- |\n| `sec-audit` | **Available** |\n| `web-client` | Tier-1 |\n";

        let mut deltas = fmt.push_chunk(md);
        deltas.extend(fmt.finish());

        let bullets: Vec<String> = deltas
            .into_iter()
            .filter_map(|d| match d {
                FormattedDelta::BulletItem(s) => Some(s),
                _ => None,
            })
            .collect();

        assert_eq!(
            bullets,
            vec![
                "  • Skill   Status",
                "  • sec-audit   Available",
                "  • web-client   Tier-1",
            ]
        );
    }

    #[test]
    fn test_64_byte_lookahead_holds_short_stream_until_finish() {
        let mut fmt = MdToPlainStreamFormatter::new();
        let deltas = fmt.push_chunk("**halo");
        assert!(deltas.is_empty(), "short chunk <= 64 bytes should wait in lookahead");

        let flushed = fmt.push_chunk(" dunia**\n");
        // Still <= 64 bytes total, so held until more bytes or finish()
        assert!(flushed.is_empty());

        let final_deltas = fmt.finish();
        assert!(matches!(
            final_deltas.as_slice(),
            [FormattedDelta::PlainText(s)] if s == "halo dunia\n"
        ));
    }

    #[test]
    fn test_emoji_and_zwj_unicode_never_panics() {
        let mut fmt = MdToPlainStreamFormatter::new();
        let md = "### 🚀 Ringkasan 😎🔥\n\n- ✅ **Status**: 👨‍💻 siap di 🇮🇩!\n- 🧠 `kode_uji`: [Link 📌](https://example.com/🚀)\n\n```rust\nlet icon = \"⚡🧠\";\n```\n";
        let mut out = Vec::new();
        // Feed char-by-char to stress 64-byte lookahead with 4-byte UTF-8 emojis
        for ch in md.chars() {
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            out.extend(fmt.push_chunk(s));
        }
        out.extend(fmt.finish());
        assert!(out.iter().any(|d| matches!(d, FormattedDelta::Heading(h) if h.contains("🚀"))));
        assert!(out.iter().any(|d| matches!(d, FormattedDelta::CodeBlockEnd { full_raw_code } if full_raw_code.contains("⚡🧠"))));
    }

    #[test]
    fn test_long_no_newline_prose_streams_incrementally_without_midword_or_utf8_panic() {
        let mut fmt = MdToPlainStreamFormatter::new();
        let long_prose = "Ini adalah paragraf panjang sekali tanpa baris baru 😎🚀 yang harus tetap mengalir secara bertahap ke layar tanpa terpotong di tengah kata atau panik pada karakter multi-byte UTF-8 seperti 🇮🇩 dan 👨‍💻 saat streaming berlangsung.";

        let mut emitted_before_finish = String::new();
        for ch in long_prose.chars() {
            let mut buf = [0u8; 4];
            for d in fmt.push_chunk(ch.encode_utf8(&mut buf)) {
                if let FormattedDelta::PlainText(s) = d {
                    emitted_before_finish.push_str(&s);
                }
            }
        }
        assert!(
            !emitted_before_finish.is_empty(),
            "long no-newline prose should stream incrementally before finish()"
        );
        assert!(
            emitted_before_finish.ends_with(char::is_whitespace),
            "incremental flush should split cleanly on whitespace: {emitted_before_finish:?}"
        );

        let mut full = emitted_before_finish;
        for d in fmt.finish() {
            if let FormattedDelta::PlainText(s) = d {
                full.push_str(&s);
            }
        }
        assert_eq!(full, long_prose);
    }
}
