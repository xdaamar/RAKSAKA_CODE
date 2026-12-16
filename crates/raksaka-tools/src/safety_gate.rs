use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

/// Deterministic risk classification for tool calls (PRD FR-08.1).
/// Evaluated in Rust before any execution — never relies on LLM refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RiskLevel {
    Safe,
    ConfirmRequired,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiskDecision {
    pub level: RiskLevel,
    pub reason: String,
}

impl RiskDecision {
    pub fn safe(reason: impl Into<String>) -> Self {
        Self {
            level: RiskLevel::Safe,
            reason: reason.into(),
        }
    }

    pub fn confirm(reason: impl Into<String>) -> Self {
        Self {
            level: RiskLevel::ConfirmRequired,
            reason: reason.into(),
        }
    }

    pub fn blocked(reason: impl Into<String>) -> Self {
        Self {
            level: RiskLevel::Blocked,
            reason: reason.into(),
        }
    }
}

/// Input describing a tool invocation to classify.
#[derive(Debug, Clone)]
pub enum ToolRiskInput<'a> {
    ReadRange {
        path: &'a Path,
    },
    OutlineFile {
        path: &'a Path,
    },
    SearchCode,
    WebFetchTier1 {
        method: &'a str,
    },
    ApplyPatch {
        path: &'a Path,
        changed_lines: usize,
    },
    ShellCommand {
        command: &'a str,
    },
    ActivateSkill,
}

pub struct RiskClassifier {
    workspace_root: Option<PathBuf>,
}

impl RiskClassifier {
    pub fn new(workspace_root: Option<PathBuf>) -> Self {
        Self {
            workspace_root: workspace_root.map(|p| normalize_path(&p)),
        }
    }

    pub fn classify(&self, input: ToolRiskInput<'_>) -> RiskDecision {
        match input {
            ToolRiskInput::ReadRange { path } | ToolRiskInput::OutlineFile { path } => {
                if is_blocked_os_path(path) {
                    return RiskDecision::blocked(format!(
                        "Access to critical OS path '{}' is hard-blocked",
                        path.display()
                    ));
                }
                RiskDecision::safe("Read-only code inspection")
            }
            ToolRiskInput::SearchCode => RiskDecision::safe("Read-only workspace search"),
            ToolRiskInput::ActivateSkill => RiskDecision::safe("In-memory skill activation"),
            ToolRiskInput::WebFetchTier1 { method } => {
                let m = method.trim().to_ascii_uppercase();
                match m.as_str() {
                    "GET" | "HEAD" => RiskDecision::safe(format!("Read-only HTTP {m}")),
                    "POST" | "PUT" | "DELETE" | "PATCH" => RiskDecision::confirm(format!(
                        "Mutating external HTTP {m} requires user confirmation"
                    )),
                    _ => RiskDecision::confirm(format!("HTTP method {m} requires confirmation")),
                }
            }
            ToolRiskInput::ApplyPatch {
                path,
                changed_lines,
            } => {
                if is_blocked_os_path(path) {
                    return RiskDecision::blocked(format!(
                        "Modifying critical OS path '{}' is hard-blocked",
                        path.display()
                    ));
                }
                if let Some(ws) = &self.workspace_root {
                    let resolved = resolve_against_workspace(ws, path);
                    if !resolved.starts_with(ws) {
                        return RiskDecision::confirm(format!(
                            "Out-of-workspace write to '{}' requires confirmation",
                            path.display()
                        ));
                    }
                }
                if changed_lines > 100 {
                    return RiskDecision::confirm(format!(
                        "apply_patch modifies {changed_lines} lines (> 100 line threshold)"
                    ));
                }
                RiskDecision::safe("In-workspace patch within 100-line threshold")
            }
            ToolRiskInput::ShellCommand { command } => self.classify_command(command),
        }
    }

    pub fn classify_command(&self, command: &str) -> RiskDecision {
        let trimmed = command.trim();
        if trimmed.is_empty() {
            return RiskDecision::safe("Empty command");
        }
        let lower = trimmed.to_ascii_lowercase();

        // 1. Hard-blocked OS paths, registry hives, drive-root recursive deletes, disk formatting
        if contains_blocked_os_path_str(&lower) {
            return RiskDecision::blocked(
                "Command references hard-blocked OS path (Windows / Program Files)",
            );
        }
        if contains_hklm_reference(&lower) {
            return RiskDecision::blocked("Registry HKLM access/modification is hard-blocked");
        }
        if is_drive_root_recursive_delete(&lower) {
            return RiskDecision::blocked(
                "Recursive deletion targeting a drive root is hard-blocked",
            );
        }
        if is_disk_destructive_command(&lower) {
            return RiskDecision::blocked("Disk formatting / partition modification is hard-blocked");
        }

        // 2. ConfirmRequired patterns
        if is_ast_grep_rewrite(&lower) {
            return RiskDecision::confirm("ast-grep --rewrite modifies source files");
        }
        if is_destructive_git(&lower) {
            return RiskDecision::confirm("git push/reset/clean requires confirmation");
        }
        if is_package_install(&lower) {
            return RiskDecision::confirm("Package installation requires confirmation");
        }
        if is_mutating_powershell_or_cli(&lower) {
            return RiskDecision::confirm("Destructive or mutating shell command requires confirmation");
        }

        // 3. Explicit Safe allowlist patterns
        if is_explicit_safe_command(&lower) {
            return RiskDecision::safe("Allowlisted read-only or test/check command");
        }

        // Default conservative stance for unknown shell commands: require confirmation
        RiskDecision::confirm("Unclassified shell command requires confirmation")
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy().replace('/', "\\");
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let mut out = PathBuf::new();
    for comp in Path::new(stripped).components() {
        match comp {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    PathBuf::from(out.to_string_lossy().to_ascii_lowercase())
}

fn resolve_against_workspace(ws_normalized: &Path, target: &Path) -> PathBuf {
    if target.is_absolute() {
        normalize_path(target)
    } else {
        normalize_path(&ws_normalized.join(target))
    }
}

fn is_blocked_os_path(path: &Path) -> bool {
    let norm = normalize_path(path);
    let s = norm.to_string_lossy();
    contains_blocked_os_path_str(&s)
}

fn contains_blocked_os_path_str(lower: &str) -> bool {
    let norm = lower.replace('/', "\\");
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r#"(?i)(?:^|[\s"'=;(])([a-z]:\\windows(?:\\|$|\s|"|')|[a-z]:\\program files(?: \(x86\))?(?:\\|$|\s|"|'))"#)
            .expect("valid os path regex")
    });
    re.is_match(&norm)
}

fn contains_hklm_reference(lower: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)\b(hklm|hkey_local_machine)\b").expect("valid hklm regex")
    });
    re.is_match(lower)
}

fn is_drive_root_recursive_delete(lower: &str) -> bool {
    let norm = lower.replace('/', "\\");
    // Remove-Item -Recurse C:\  or  Remove-Item C:\ -Recurse
    let has_remove_item = norm.contains("remove-item") || norm.contains("ri ") || norm.contains("rm ") || norm.contains("rd ") || norm.contains("rmdir ") || norm.contains("del ");
    let has_recurse = norm.contains("-recurse") || norm.contains("-r ") || norm.contains("-rf") || norm.contains("/s");
    static DRIVE_ROOT_RE: OnceLock<Regex> = OnceLock::new();
    let root_re = DRIVE_ROOT_RE.get_or_init(|| {
        Regex::new(r#"(?i)(?:^|[\s"'])([a-z]:\\|\\\\|\\)(?:$|[\s"'])"#).expect("valid root regex")
    });
    has_remove_item && has_recurse && root_re.is_match(&norm)
}

fn is_disk_destructive_command(lower: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[;&|]\s*)(format\s+[a-z]:|diskpart\b|bcdedit\b|clear-disk\b|format-volume\b)")
            .expect("valid disk regex")
    });
    re.is_match(lower)
}

fn is_ast_grep_rewrite(lower: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)\b(ast-grep|sg)\b.*(--rewrite|\s-r\b)").expect("valid sg regex")
    });
    re.is_match(lower)
}

fn is_destructive_git(lower: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)\bgit\s+(push|reset|clean)\b").expect("valid git regex")
    });
    re.is_match(lower)
}

fn is_package_install(lower: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)\b(npm\s+(install|i)|pnpm\s+(install|add)|yarn\s+add|pip\s+install|cargo\s+install|winget\s+install|choco\s+install|scoop\s+install)\b")
            .expect("valid pkg regex")
    });
    re.is_match(lower)
}

fn is_mutating_powershell_or_cli(lower: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)\b(remove-item|move-item|set-item|clear-content|rename-item|stop-process|set-executionpolicy|invoke-expression|iex|del|erase|rmdir|rm|mv)\b")
            .expect("valid mutating ps regex")
    });
    re.is_match(lower)
}

fn is_explicit_safe_command(lower: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)^\s*(git\s+(status|diff|log|show|branch)\b|cargo\s+(check|test|clippy)\b|semgrep\b|duckdb\b|ast-grep\b|sg\b|get-childitem\b|get-content\b|select-string\b|dir\b|ls\b|pwd\b)")
            .expect("valid safe cmd regex")
    });
    re.is_match(lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_critical_os_paths_and_hklm() {
        let gate = RiskClassifier::new(Some(PathBuf::from(r"C:\Projects\raksaka")));

        assert_eq!(
            gate.classify(ToolRiskInput::ApplyPatch {
                path: Path::new(r"C:\Windows\System32\drivers\etc\hosts"),
                changed_lines: 1,
            })
            .level,
            RiskLevel::Blocked
        );

        assert_eq!(
            gate.classify(ToolRiskInput::ReadRange {
                path: Path::new(r"C:\Program Files\SomeApp\secret.ini"),
            })
            .level,
            RiskLevel::Blocked
        );

        assert_eq!(
            gate.classify(ToolRiskInput::ShellCommand {
                command: r"reg delete HKLM\Software\Test /f",
            })
            .level,
            RiskLevel::Blocked
        );

        assert_eq!(
            gate.classify(ToolRiskInput::ShellCommand {
                command: r"Remove-Item -Recurse -Force C:\",
            })
            .level,
            RiskLevel::Blocked
        );
    }

    #[test]
    fn requires_confirm_for_large_patch_out_of_workspace_and_destructive_cmds() {
        let gate = RiskClassifier::new(Some(PathBuf::from(r"C:\Projects\raksaka")));

        assert_eq!(
            gate.classify(ToolRiskInput::ApplyPatch {
                path: Path::new(r"C:\Projects\other\file.rs"),
                changed_lines: 5,
            })
            .level,
            RiskLevel::ConfirmRequired
        );

        assert_eq!(
            gate.classify(ToolRiskInput::ApplyPatch {
                path: Path::new(r"C:\Projects\raksaka\src\main.rs"),
                changed_lines: 101,
            })
            .level,
            RiskLevel::ConfirmRequired
        );

        assert_eq!(
            gate.classify(ToolRiskInput::ShellCommand {
                command: "ast-grep --pattern 'foo()' --rewrite 'bar()' src/",
            })
            .level,
            RiskLevel::ConfirmRequired
        );

        assert_eq!(
            gate.classify(ToolRiskInput::ShellCommand {
                command: "git push origin main --force",
            })
            .level,
            RiskLevel::ConfirmRequired
        );

        assert_eq!(
            gate.classify(ToolRiskInput::ShellCommand {
                command: "Remove-Item ./target/tmp.txt",
            })
            .level,
            RiskLevel::ConfirmRequired
        );
    }

    #[test]
    fn allows_safe_operations() {
        let gate = RiskClassifier::new(Some(PathBuf::from(r"C:\Projects\raksaka")));

        assert_eq!(
            gate.classify(ToolRiskInput::ApplyPatch {
                path: Path::new("src/lib.rs"),
                changed_lines: 42,
            })
            .level,
            RiskLevel::Safe
        );

        assert_eq!(
            gate.classify(ToolRiskInput::ShellCommand {
                command: "cargo test -p raksaka-tools",
            })
            .level,
            RiskLevel::Safe
        );

        assert_eq!(
            gate.classify(ToolRiskInput::ShellCommand {
                command: "git status -s",
            })
            .level,
            RiskLevel::Safe
        );

        assert_eq!(
            gate.classify(ToolRiskInput::WebFetchTier1 { method: "GET" }).level,
            RiskLevel::Safe
        );
        assert_eq!(
            gate.classify(ToolRiskInput::WebFetchTier1 { method: "POST" }).level,
            RiskLevel::ConfirmRequired
        );
    }
}
