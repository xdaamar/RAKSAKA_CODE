use ignore::WalkBuilder;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SearchError {
    #[error("Invalid search regex: {0}")]
    InvalidRegex(#[from] regex::Error),
    #[error("Workspace path does not exist: {0}")]
    MissingRoot(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchOptions {
    pub case_insensitive: bool,
    pub max_results: usize,
    pub extension_filter: Option<String>,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            case_insensitive: false,
            max_results: 100,
            extension_filter: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchMatch {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub matches: Vec<SearchMatch>,
    pub truncated: bool,
}

/// Fast `.gitignore`-aware workspace code search.
pub fn search_code(
    root: &Path,
    pattern: &str,
    options: &SearchOptions,
) -> Result<SearchResponse, SearchError> {
    if !root.exists() {
        return Err(SearchError::MissingRoot(root.display().to_string()));
    }

    let regex = RegexBuilder::new(pattern)
        .case_insensitive(options.case_insensitive)
        .build()?;

    let mut matches = Vec::new();
    let mut truncated = false;
    let ext_filter = options
        .extension_filter
        .as_deref()
        .map(|s| s.trim_start_matches('.').to_ascii_lowercase());

    let walker = WalkBuilder::new(root)
        .hidden(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .build();

    for entry in walker.flatten() {
        if !entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
            continue;
        }
        let path = entry.path();
        if let Some(ref ext) = ext_filter {
            let matches_ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case(ext))
                .unwrap_or(false);
            if !matches_ext {
                continue;
            }
        }

        // Skip large or binary files (> 2 MB) to keep RAM usage minimal
        if let Ok(meta) = entry.metadata() {
            if meta.len() > 2 * 1024 * 1024 {
                continue;
            }
        }

        let Ok(content) = fs::read_to_string(path) else {
            continue;
        };

        let rel_path = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");

        for (idx, line) in content.lines().enumerate() {
            if let Some(m) = regex.find(line) {
                matches.push(SearchMatch {
                    file: rel_path.clone(),
                    line: idx + 1,
                    column: m.start() + 1,
                    text: line.trim_end().to_string(),
                });
                if matches.len() >= options.max_results {
                    truncated = true;
                    return Ok(SearchResponse { matches, truncated });
                }
            }
        }
    }

    Ok(SearchResponse { matches, truncated })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn search_respects_gitignore_and_finds_matches() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("raksaka_search_{nanos}"));
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::create_dir_all(dir.join("target")).unwrap();

        fs::write(dir.join(".gitignore"), "target/\n").unwrap();
        fs::write(dir.join("src/main.rs"), "fn needle_fn() {}\n").unwrap();
        fs::write(dir.join("target/ignored.rs"), "fn needle_fn() {}\n").unwrap();

        let res = search_code(&dir, "needle_fn", &SearchOptions::default()).unwrap();
        assert_eq!(res.matches.len(), 1);
        assert_eq!(res.matches[0].file, "src/main.rs");
        assert_eq!(res.matches[0].line, 1);

        let _ = fs::remove_dir_all(&dir);
    }
}
