use ignore::WalkBuilder;
use regex::Regex;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

const MAX_FILES: usize = 150;
const MAX_LINES: usize = 50;
const MAX_FILE_BYTES: u64 = 512 * 1024;

/// Static complexity & allocation scanner (`<= 50` lines, UTF-8 safe).
/// Detects: nested loops, `.clone()` in loops, `Regex::new` in loops,
/// sync I/O inside `async fn`, and potential N+1 SQL queries inside loops.
pub fn run_perf_check(root: &Path, target_subpath: Option<&str>) -> Result<String, String> {
    let scan_root = match target_subpath.map(str::trim).filter(|s| !s.is_empty()) {
        Some(sub) => {
            let p = Path::new(sub);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                root.join(p)
            }
        }
        None => root.to_path_buf(),
    };
    if !scan_root.exists() {
        return Err(format!("Path tidak ditemukan: {}", scan_root.display()));
    }

    let mut findings: Vec<String> = Vec::new();
    let mut scanned = 0usize;

    let walker = WalkBuilder::new(&scan_root)
        .hidden(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !matches!(name.as_ref(), ".git" | "target" | "node_modules" | "dist")
        })
        .build();

    for entry in walker.flatten() {
        if scanned >= MAX_FILES || findings.len() >= MAX_LINES {
            break;
        }
        if !entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
            continue;
        }
        let path = entry.path();
        if !is_source_file(path) {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if meta.len() > MAX_FILE_BYTES {
                continue;
            }
        }
        let Ok(content) = fs::read_to_string(path) else {
            continue;
        };
        scanned += 1;
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");

        scan_file(&rel, &content, &mut findings);
    }

    if findings.is_empty() {
        Ok(format!(
            "[perf-check] Bersih: 0 temuan performa di {scanned} file."
        ))
    } else {
        Ok(format!(
            "[perf-check] {} temuan di {scanned} file:\n{}",
            findings.len(),
            cap_lines(&findings, MAX_LINES)
        ))
    }
}

fn scan_file(rel: &str, content: &str, findings: &mut Vec<String>) {
    static LOOP_RE: OnceLock<Regex> = OnceLock::new();
    static ASYNC_FN_RE: OnceLock<Regex> = OnceLock::new();
    let loop_re = LOOP_RE.get_or_init(|| Regex::new(r"^\s*(?:for|while|loop)\b").unwrap());
    let async_re = ASYNC_FN_RE.get_or_init(|| Regex::new(r"\basync\s+(?:fn|def|function)\b").unwrap());

    let mut brace_depth: i32 = 0;
    let mut loop_depths: Vec<i32> = Vec::new();
    let mut async_depth: Option<i32> = None;

    for (idx, line) in content.lines().enumerate() {
        if findings.len() >= MAX_LINES {
            break;
        }
        let trimmed = line.trim();
        let line_no = idx + 1;

        if async_re.is_match(trimmed) && async_depth.is_none() {
            async_depth = Some(brace_depth);
        }

        let in_loop = !loop_depths.is_empty();
        if loop_re.is_match(trimmed) {
            if in_loop {
                findings.push(format!("- [PERF] {rel}:{line_no} — Nested loop (O(n^2)?)"));
            }
            loop_depths.push(brace_depth);
        }

        if in_loop {
            if trimmed.contains(".clone()") {
                findings.push(format!("- [ALLOC] {rel}:{line_no} — `.clone()` inside loop"));
            }
            if trimmed.contains("Regex::new(") {
                findings.push(format!(
                    "- [PERF] {rel}:{line_no} — `Regex::new` inside loop (hoist with OnceLock)"
                ));
            }
            let lower = trimmed.to_ascii_lowercase();
            if lower.contains("select ") && (lower.contains("query") || lower.contains("execute")) {
                findings.push(format!("- [N+1] {rel}:{line_no} — Potential SQL query inside loop"));
            }
        }

        if async_depth.is_some()
            && (trimmed.contains("std::fs::read")
                || trimmed.contains("std::fs::write")
                || trimmed.contains("std::thread::sleep"))
        {
            findings.push(format!(
                "- [BLOCKING] {rel}:{line_no} — Sync I/O or sleep inside async fn"
            ));
        }

        for ch in trimmed.chars() {
            if ch == '{' {
                brace_depth += 1;
            } else if ch == '}' {
                brace_depth = (brace_depth - 1).max(0);
                while let Some(&d) = loop_depths.last() {
                    if brace_depth <= d {
                        loop_depths.pop();
                    } else {
                        break;
                    }
                }
                if let Some(ad) = async_depth {
                    if brace_depth <= ad {
                        async_depth = None;
                    }
                }
            }
        }
    }
}

fn is_source_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("rs" | "ts" | "tsx" | "js" | "py" | "go")
    )
}

fn cap_lines(lines: &[String], max_lines: usize) -> String {
    if lines.len() <= max_lines {
        lines.join("\n")
    } else {
        lines[..max_lines].join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn detects_perf_antipatterns_in_loops_and_async() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("raksaka_perf_check_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        let sample = r#"
async fn handler(items: Vec<String>) {
    let _ = std::fs::read_to_string("a.txt");
    for x in items {
        for y in 0..10 {
            let _c = x.clone();
            let _r = Regex::new("abc");
        }
    }
}
"#;
        fs::write(dir.join("lib.rs"), sample).unwrap();
        let report = run_perf_check(&dir, None).unwrap();
        assert!(report.contains("Nested loop"));
        assert!(report.contains(".clone()"));
        assert!(report.contains("Regex::new"));
        assert!(report.contains("Sync I/O"));
        let _ = fs::remove_dir_all(&dir);
    }
}
