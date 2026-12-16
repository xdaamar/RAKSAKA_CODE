use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use thiserror::Error;

pub const MAX_READ_LINES: usize = 120;
pub const MAX_LIST_DIR_ENTRIES: usize = 100;

#[derive(Debug, Error)]
pub enum CodeReaderError {
    #[error("I/O error reading '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Invalid line range: start_line ({start}) must be >= 1 and <= end_line ({end})")]
    InvalidRange { start: usize, end: usize },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolOutline {
    pub kind: String,
    pub name: String,
    pub start_line: usize,
    pub end_line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadRangeResult {
    pub path: String,
    pub total_lines: usize,
    pub shown_start: usize,
    pub shown_end: usize,
    pub truncated: bool,
    pub numbered_text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Language {
    Rust,
    JsTs,
    Python,
    Go,
    Cpp,
    Unknown,
}

impl Language {
    fn from_path(path: &Path) -> Self {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref()
        {
            Some("rs") => Self::Rust,
            Some("js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs") => Self::JsTs,
            Some("py" | "pyw") => Self::Python,
            Some("go") => Self::Go,
            Some("c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hh") => Self::Cpp,
            _ => Self::Unknown,
        }
    }
}

/// Read up to `MAX_READ_LINES` (120) lines from `path` with explicit 1-based line numbers.
pub fn read_range(
    path: &Path,
    start_line: usize,
    end_line: usize,
) -> Result<ReadRangeResult, CodeReaderError> {
    if start_line == 0 || end_line < start_line {
        return Err(CodeReaderError::InvalidRange {
            start: start_line,
            end: end_line,
        });
    }

    let content = fs::read_to_string(path).map_err(|source| CodeReaderError::Io {
        path: path.display().to_string(),
        source,
    })?;

    let lines: Vec<&str> = content.lines().collect();
    let total_lines = lines.len();

    if total_lines == 0 || start_line > total_lines {
        return Ok(ReadRangeResult {
            path: path.display().to_string(),
            total_lines,
            shown_start: start_line,
            shown_end: start_line.saturating_sub(1),
            truncated: false,
            numbered_text: String::new(),
        });
    }

    let requested_end = end_line.min(total_lines);
    let capped_end = requested_end.min(start_line + MAX_READ_LINES - 1);
    let truncated = requested_end > capped_end;

    let width = capped_end.to_string().len().max(3);
    let mut out = String::new();
    for (idx, line) in lines.iter().enumerate().take(capped_end).skip(start_line - 1) {
        let line_no = idx + 1;
        out.push_str(&format!("{line_no:>width$} | {line}\n"));
    }

    Ok(ReadRangeResult {
        path: path.display().to_string(),
        total_lines,
        shown_start: start_line,
        shown_end: capped_end,
        truncated,
        numbered_text: out,
    })
}

/// Extract structural symbols (functions, structs, classes, traits, impls, etc.) with line ranges.
pub fn outline_file(path: &Path) -> Result<Vec<SymbolOutline>, CodeReaderError> {
    let content = fs::read_to_string(path).map_err(|source| CodeReaderError::Io {
        path: path.display().to_string(),
        source,
    })?;
    let lang = Language::from_path(path);
    Ok(outline_source(&content, lang))
}

pub fn format_outline(symbols: &[SymbolOutline]) -> String {
    if symbols.is_empty() {
        return "(no symbols found)".to_string();
    }
    symbols
        .iter()
        .map(|s| format!("{} {} (L{}-L{})", s.kind, s.name, s.start_line, s.end_line))
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirEntryItem {
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListDirResult {
    pub root: String,
    pub entries: Vec<DirEntryItem>,
    pub truncated: bool,
}

/// List files and folders inside `dir` (respecting `.gitignore`, bounded to `MAX_LIST_DIR_ENTRIES` = 100).
pub fn list_dir(dir: &Path, max_depth: Option<usize>) -> Result<ListDirResult, CodeReaderError> {
    if !dir.exists() {
        return Err(CodeReaderError::Io {
            path: dir.display().to_string(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "directory does not exist"),
        });
    }

    let walker = ignore::WalkBuilder::new(dir)
        .hidden(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .max_depth(Some(max_depth.unwrap_or(2)))
        .build();

    let mut entries = Vec::new();
    let mut truncated = false;

    for entry in walker.flatten() {
        let p = entry.path();
        if p == dir {
            continue;
        }
        let rel = p
            .strip_prefix(dir)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/");
        let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
        let size_bytes = if is_dir {
            0
        } else {
            entry.metadata().map(|m| m.len()).unwrap_or(0)
        };
        entries.push(DirEntryItem {
            path: rel,
            is_dir,
            size_bytes,
        });
        if entries.len() >= MAX_LIST_DIR_ENTRIES {
            truncated = true;
            break;
        }
    }

    Ok(ListDirResult {
        root: dir.display().to_string(),
        entries,
        truncated,
    })
}

fn outline_source(content: &str, lang: Language) -> Vec<SymbolOutline> {
    let lines: Vec<&str> = content.lines().collect();
    match lang {
        Language::Python => outline_python(&lines),
        Language::Rust => outline_brace_lang(&lines, match_rust_symbol),
        Language::JsTs => outline_brace_lang(&lines, match_jsts_symbol),
        Language::Go => outline_brace_lang(&lines, match_go_symbol),
        Language::Cpp => outline_brace_lang(&lines, match_cpp_symbol),
        Language::Unknown => outline_brace_lang(&lines, match_generic_symbol),
    }
}

fn outline_brace_lang(
    lines: &[&str],
    matcher: fn(&str) -> Option<(String, String)>,
) -> Vec<SymbolOutline> {
    let mut symbols = Vec::new();
    let total = lines.len();

    for i in 0..total {
        let trimmed = lines[i].trim();
        if trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with("/*")
            || trimmed.starts_with('*')
        {
            continue;
        }
        if let Some((kind, name)) = matcher(trimmed) {
            let end_line = find_brace_block_end(lines, i).unwrap_or(i + 1);
            symbols.push(SymbolOutline {
                kind,
                name,
                start_line: i + 1,
                end_line,
            });
        }
    }
    symbols
}

fn find_brace_block_end(lines: &[&str], start_idx: usize) -> Option<usize> {
    let mut depth: i32 = 0;
    let mut saw_open = false;
    let search_limit = (start_idx + 2000).min(lines.len());

    for (offset, line) in lines[start_idx..search_limit].iter().enumerate() {
        let mut in_str = false;
        let mut prev = '\0';
        for ch in line.chars() {
            if ch == '"' && prev != '\\' {
                in_str = !in_str;
            }
            if !in_str {
                if ch == '{' {
                    depth += 1;
                    saw_open = true;
                } else if ch == '}' {
                    depth -= 1;
                    if saw_open && depth <= 0 {
                        return Some(start_idx + offset + 1);
                    }
                } else if !saw_open && ch == ';' {
                    // Single-line declaration (e.g., trait method signature or type alias)
                    return Some(start_idx + offset + 1);
                }
            }
            prev = ch;
        }
    }
    None
}

fn outline_python(lines: &[&str]) -> Vec<SymbolOutline> {
    static PY_RE: OnceLock<Regex> = OnceLock::new();
    let re = PY_RE.get_or_init(|| {
        Regex::new(r"^(\s*)(?:async\s+)?(def|class)\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap()
    });

    let mut symbols = Vec::new();
    for i in 0..lines.len() {
        if let Some(caps) = re.captures(lines[i]) {
            let indent = caps[1].len();
            let kind = caps[2].to_string();
            let name = caps[3].to_string();
            let mut end_idx = i;
            for (j, l) in lines.iter().enumerate().skip(i + 1) {
                let t = l.trim();
                if t.is_empty() || t.starts_with('#') {
                    continue;
                }
                let cur_indent = l.len() - l.trim_start().len();
                if cur_indent <= indent {
                    break;
                }
                end_idx = j;
            }
            symbols.push(SymbolOutline {
                kind,
                name,
                start_line: i + 1,
                end_line: end_idx + 1,
            });
        }
    }
    symbols
}

fn match_rust_symbol(line: &str) -> Option<(String, String)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(
            r"^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?(fn|struct|enum|trait|impl|mod|type)\s+([A-Za-z_][A-Za-z0-9_<>:]*)",
        )
        .unwrap()
    });
    re.captures(line)
        .map(|c| (c[1].to_string(), c[2].to_string()))
}

fn match_jsts_symbol(line: &str) -> Option<(String, String)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(
            r"^(?:export\s+(?:default\s+)?)?(?:async\s+)?(function|class|interface|type|enum)\s+([A-Za-z_$][A-Za-z0-9_$]*)",
        )
        .unwrap()
    });
    if let Some(c) = re.captures(line) {
        return Some((c[1].to_string(), c[2].to_string()));
    }
    static ARROW_RE: OnceLock<Regex> = OnceLock::new();
    let arrow_re = ARROW_RE.get_or_init(|| {
        Regex::new(r"^(?:export\s+)?(?:const|let|var)\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*=\s*(?:async\s*)?\([^)]*\)\s*=>")
            .unwrap()
    });
    arrow_re
        .captures(line)
        .map(|c| ("fn".to_string(), c[1].to_string()))
}

fn match_go_symbol(line: &str) -> Option<(String, String)> {
    static FUNC_RE: OnceLock<Regex> = OnceLock::new();
    let func_re = FUNC_RE.get_or_init(|| {
        Regex::new(r"^func\s+(?:\([^)]+\)\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*\(").unwrap()
    });
    if let Some(c) = func_re.captures(line) {
        return Some(("func".to_string(), c[1].to_string()));
    }
    static TYPE_RE: OnceLock<Regex> = OnceLock::new();
    let type_re = TYPE_RE.get_or_init(|| {
        Regex::new(r"^type\s+([A-Za-z_][A-Za-z0-9_]*)\s+(struct|interface)\b").unwrap()
    });
    type_re
        .captures(line)
        .map(|c| (c[2].to_string(), c[1].to_string()))
}

fn match_cpp_symbol(line: &str) -> Option<(String, String)> {
    static TYPE_RE: OnceLock<Regex> = OnceLock::new();
    let type_re = TYPE_RE.get_or_init(|| {
        Regex::new(r"^(?:template\s*<[^>]*>\s*)?(class|struct|enum|namespace)\s+([A-Za-z_][A-Za-z0-9_]*)")
            .unwrap()
    });
    if let Some(c) = type_re.captures(line) {
        return Some((c[1].to_string(), c[2].to_string()));
    }
    static FN_RE: OnceLock<Regex> = OnceLock::new();
    let fn_re = FN_RE.get_or_init(|| {
        Regex::new(r"^(?:static\s+|inline\s+|virtual\s+|const\s+)*[A-Za-z_][A-Za-z0-9_:<>*&\s]+\s+([A-Za-z_][A-Za-z0-9_:~]*)\s*\([^;]*$").unwrap()
    });
    fn_re
        .captures(line)
        .filter(|_| !line.starts_with("if ") && !line.starts_with("for ") && !line.starts_with("while "))
        .map(|c| ("fn".to_string(), c[1].to_string()))
}

fn match_generic_symbol(line: &str) -> Option<(String, String)> {
    match_rust_symbol(line).or_else(|| match_jsts_symbol(line))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn read_range_enforces_120_line_cap() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("raksaka_read_{nanos}.txt"));
        let content: String = (1..=200).map(|i| format!("line {i}\n")).collect();
        fs::write(&path, content).unwrap();

        let res = read_range(&path, 10, 190).unwrap();
        assert_eq!(res.shown_start, 10);
        assert_eq!(res.shown_end, 129);
        assert!(res.truncated);
        assert!(res.numbered_text.contains(" 10 | line 10"));
        assert!(res.numbered_text.contains("129 | line 129"));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn outlines_rust_and_python_symbols() {
        let rust_src = r#"
pub struct Engine {
    x: i32,
}

impl Engine {
    pub fn run(&self) -> i32 {
        self.x
    }
}
"#;
        let rust_syms = outline_source(rust_src, Language::Rust);
        assert_eq!(rust_syms.len(), 3);
        assert_eq!(rust_syms[0].kind, "struct");
        assert_eq!(rust_syms[0].name, "Engine");
        assert_eq!(rust_syms[0].start_line, 2);
        assert_eq!(rust_syms[0].end_line, 4);
        assert_eq!(rust_syms[2].kind, "fn");
        assert_eq!(rust_syms[2].name, "run");

        let py_src = "class Worker:\n    def execute(self):\n        return 1\n\ndef top():\n    pass\n";
        let py_syms = outline_source(py_src, Language::Python);
        assert_eq!(py_syms.len(), 3);
        assert_eq!(py_syms[0].name, "Worker");
        assert_eq!(py_syms[0].end_line, 3);
        assert_eq!(py_syms[2].name, "top");
    }

    #[test]
    fn list_dir_respects_gitignore_and_bounds() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("raksaka_listdir_{nanos}"));
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::create_dir_all(dir.join("ignored_dir")).unwrap();
        fs::write(dir.join(".gitignore"), "ignored_dir/\n").unwrap();
        fs::write(dir.join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(dir.join("ignored_dir/secret.txt"), "secret").unwrap();

        let res = list_dir(&dir, Some(2)).unwrap();
        assert!(res.entries.iter().any(|e| e.path == "src/main.rs"));
        assert!(!res.entries.iter().any(|e| e.path.contains("ignored_dir")));

        let _ = fs::remove_dir_all(&dir);
    }
}
