use ignore::WalkBuilder;
use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

const MAX_FILES: usize = 150;
const MAX_LINES: usize = 50;
const MAX_FILE_BYTES: u64 = 512 * 1024;

/// Pure-Rust cross-file import & reference mapper (`.rs`, `.ts`, `.tsx`, `.js`, `.py`, `.go`).
/// Answers which files import/reference a given symbol or summarizes the project import graph.
pub fn query_memory_graph(root: &Path, symbol: Option<&str>) -> Result<String, String> {
    if !root.exists() {
        return Err(format!("Workspace tidak ditemukan: {}", root.display()));
    }

    let query = symbol.map(str::trim).filter(|s| !s.is_empty());
    let mut lines: Vec<String> = Vec::new();
    let mut scanned = 0usize;

    let walker = WalkBuilder::new(root)
        .hidden(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !matches!(name.as_ref(), ".git" | "target" | "node_modules" | "dist")
        })
        .build();

    let mut edges: Vec<String> = Vec::new();
    for entry in walker.flatten() {
        if scanned >= MAX_FILES {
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

        if let Some(sym) = query {
            let mut hit_lines = Vec::new();
            for (idx, line) in content.lines().enumerate() {
                if line.contains(sym) {
                    hit_lines.push(idx + 1);
                    if hit_lines.len() >= 6 {
                        break;
                    }
                }
            }
            if !hit_lines.is_empty() {
                let nums = hit_lines
                    .iter()
                    .map(|n| format!("L{n}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                edges.push(format!("- {rel}: {nums}"));
            }
        } else {
            let imports = extract_imports(&content);
            if !imports.is_empty() {
                let summary = imports.into_iter().take(5).collect::<Vec<_>>().join(", ");
                edges.push(format!("- {rel} -> {summary}"));
            }
        }
    }

    if let Some(sym) = query {
        lines.push(format!(
            "[memory-graph] Referensi '{sym}' ({} file dari {scanned} dipindai):",
            edges.len()
        ));
    } else {
        lines.push(format!(
            "[memory-graph] Ringkasan import ({} file ber-import dari {scanned} dipindai):",
            edges.len()
        ));
    }
    lines.extend(edges);

    if lines.len() <= MAX_LINES {
        Ok(lines.join("\n"))
    } else {
        let mut out = lines[..MAX_LINES].join("\n");
        out.push_str(&format!("\n... ({} baris dipotong)", lines.len() - MAX_LINES));
        Ok(out)
    }
}

fn is_source_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go")
    )
}

fn extract_imports(content: &str) -> BTreeSet<String> {
    static IMPORT_RE: OnceLock<Regex> = OnceLock::new();
    let re = IMPORT_RE.get_or_init(|| {
        Regex::new(
            r#"(?m)^\s*(?:use\s+([A-Za-z0-9_:]+)|import\s+(?:.*?\s+from\s+)?['"]([A-Za-z0-9_@./\-]+)['"]|from\s+([A-Za-z0-9_.]+)\s+import\b|import\s+([A-Za-z0-9_.]+))"#,
        )
        .unwrap()
    });
    let mut set = BTreeSet::new();
    for caps in re.captures_iter(content) {
        if let Some(m) = caps
            .get(1)
            .or_else(|| caps.get(2))
            .or_else(|| caps.get(3))
            .or_else(|| caps.get(4))
        {
            set.insert(m.as_str().to_string());
        }
        if set.len() >= 12 {
            break;
        }
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn maps_imports_and_finds_symbol_references() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("raksaka_mem_graph_{nanos}"));
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/a.rs"), "use crate::core::Engine;\npub fn run_magic() {}\n").unwrap();
        fs::write(dir.join("src/b.rs"), "fn main() { crate::a::run_magic(); }\n").unwrap();

        let ref_report = query_memory_graph(&dir, Some("run_magic")).unwrap();
        assert!(ref_report.contains("src/a.rs"));
        assert!(ref_report.contains("src/b.rs"));

        let graph = query_memory_graph(&dir, None).unwrap();
        assert!(graph.contains("crate::core::Engine"));

        let _ = fs::remove_dir_all(&dir);
    }
}
