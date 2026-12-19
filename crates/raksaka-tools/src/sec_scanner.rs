use ignore::WalkBuilder;
use regex::Regex;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

const MAX_SCANNED_FILES: usize = 200;
const MAX_FINDINGS: usize = 60;
const MAX_FILE_BYTES: u64 = 1024 * 1024; // 1 MB cap per file

struct SecurityRule {
    id: &'static str,
    severity: &'static str,
    description: &'static str,
    regex: &'static str,
}

const RULES: &[SecurityRule] = &[
    SecurityRule {
        id: "CWE-798/SECRET",
        severity: "HIGH",
        description: "Possible hardcoded secret or API key",
        regex: r#"(?i)\b(?:api_key|apikey|secret_key|private_key|access_token|auth_token|password|passwd|db_password)\s*[:=]\s*["'][A-Za-z0-9_\-\./+=]{8,}["']"#,
    },
    SecurityRule {
        id: "CWE-798/AWS",
        severity: "HIGH",
        description: "Possible hardcoded AWS/OpenAI/GitHub token",
        regex: r"\b(?:AKIA[0-9A-Z]{16}|sk-[A-Za-z0-9]{20,}|ghp_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})\b",
    },
    SecurityRule {
        id: "CWE-89/SQLI",
        severity: "HIGH",
        description: "Possible SQL string concatenation/interpolation",
        regex: r#"(?i)\b(?:SELECT|INSERT|UPDATE|DELETE)\b.*(?:format!\s*\(|f["']|\+\s*[A-Za-z_][A-Za-z0-9_]*)"#,
    },
    SecurityRule {
        id: "CWE-94/CMD",
        severity: "HIGH",
        description: "Dangerous dynamic code evaluation or shell execution",
        regex: r"\b(?:eval\s*\(|exec\s*\(|os\.system\s*\(|subprocess\.(?:Popen|run|call)\s*\(.*shell\s*=\s*True)",
    },
    SecurityRule {
        id: "CWE-79/XSS",
        severity: "MEDIUM",
        description: "Potential DOM XSS sink",
        regex: r"\b(?:innerHTML\s*=|outerHTML\s*=|document\.write\s*\(|dangerouslySetInnerHTML\b)",
    },
    SecurityRule {
        id: "CWE-327/CRYPTO",
        severity: "MEDIUM",
        description: "Weak cryptographic hash algorithm (MD5/SHA-1)",
        regex: r"(?i)\b(?:hashlib\.md5|hashlib\.sha1|crypto\.createHash\s*\(\s*['\x22](?:md5|sha1)['\x22]|md5::compute|sha1::Sha1)\b",
    },
    SecurityRule {
        id: "CWE-295/TLS",
        severity: "HIGH",
        description: "Disabled TLS certificate verification",
        regex: r"(?i)\b(?:verify\s*=\s*False|danger_accept_invalid_certs\s*\(\s*true\s*\)|rejectUnauthorized\s*:\s*false|InsecureSkipVerify\s*:\s*true)\b",
    },
];

fn compiled_rules() -> &'static Vec<(&'static SecurityRule, Regex)> {
    static COMPILED: OnceLock<Vec<(&'static SecurityRule, Regex)>> = OnceLock::new();
    COMPILED.get_or_init(|| {
        RULES
            .iter()
            .filter_map(|r| Regex::new(r.regex).ok().map(|re| (r, re)))
            .collect()
    })
}

/// Pure-Rust OWASP/CWE SAST scanner respecting `.gitignore`.
/// Scans up to 200 source/config files and reports up to 60 findings.
pub fn scan_workspace_security(
    root: &Path,
    target_subpath: Option<&str>,
) -> Result<String, String> {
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
        return Err(format!("Path scan tidak ditemukan: {}", scan_root.display()));
    }

    let rules = compiled_rules();
    let mut findings: Vec<String> = Vec::new();
    let mut scanned_files = 0usize;

    let walker = WalkBuilder::new(&scan_root)
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !matches!(name.as_ref(), ".git" | "target" | "node_modules" | "dist")
        })
        .build();

    for entry in walker.flatten() {
        if scanned_files >= MAX_SCANNED_FILES || findings.len() >= MAX_FINDINGS {
            break;
        }
        if !entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
            continue;
        }
        let path = entry.path();
        if !is_scannable_file(path) {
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
        scanned_files += 1;

        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");

        for (line_idx, line) in content.lines().enumerate() {
            if findings.len() >= MAX_FINDINGS {
                break;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            for (rule, re) in rules {
                if re.is_match(trimmed) {
                    let snippet = truncate_chars(trimmed, 100);
                    findings.push(format!(
                        "[{}] {} {}:{} — {} | {}",
                        rule.severity,
                        rule.id,
                        rel,
                        line_idx + 1,
                        rule.description,
                        snippet
                    ));
                    if findings.len() >= MAX_FINDINGS {
                        break;
                    }
                }
            }
        }
    }

    if findings.is_empty() {
        Ok(format!(
            "[sec-audit] Bersih: 0 temuan di {scanned_files} file yang dipindai ({}).",
            scan_root.display()
        ))
    } else {
        Ok(format!(
            "[sec-audit] {} temuan di {scanned_files} file:\n{}",
            findings.len(),
            findings.join("\n")
        ))
    }
}

fn is_scannable_file(path: &Path) -> bool {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        let lower = name.to_ascii_lowercase();
        if lower == "dockerfile" || lower == ".env" || lower.starts_with(".env.") {
            return true;
        }
    }
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "go" | "sql" | "env")
    )
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn detects_secrets_sqli_eval_xss_weak_crypto_and_insecure_tls() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("raksaka_sec_scan_{nanos}"));
        fs::create_dir_all(&dir).unwrap();

        let sample = r#"
const api_key = "supersecretvalue12345";
const q = "SELECT * FROM users WHERE id=" + userId;
eval(userInput);
el.innerHTML = data;
hashlib.md5(pw)
requests.get(url, verify=False)
// emoji safe 😎🔥🚀✅🧠⚡📌🇮🇩
"#;
        fs::write(dir.join("app.js"), sample).unwrap();

        let report = scan_workspace_security(&dir, None).unwrap();
        assert!(report.contains("CWE-798/SECRET"));
        assert!(report.contains("CWE-89/SQLI"));
        assert!(report.contains("CWE-94/CMD"));
        assert!(report.contains("CWE-79/XSS"));
        assert!(report.contains("CWE-327/CRYPTO"));
        assert!(report.contains("CWE-295/TLS"));

        let _ = fs::remove_dir_all(&dir);
    }
}
