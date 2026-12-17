use crate::safety_gate::{RiskClassifier, RiskLevel, ToolRiskInput};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;
use thiserror::Error;
use tokio::process::Command;

pub const MAX_SHELL_LINES: usize = 60;
pub const HEAD_LINES: usize = 15;
pub const TAIL_LINES: usize = 45;

#[derive(Debug, Error)]
pub enum ShellExecError {
    #[error("Command blocked by SafetyGate: {0}")]
    Blocked(String),
    #[error("Command requires user confirmation: {0}")]
    ConfirmationRequired(String),
    #[error("Command execution failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("Command timed out after {0}s")]
    Timeout(u64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TruncatedOutput {
    pub text: String,
    pub total_lines: usize,
    pub omitted_lines: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellExecResult {
    pub exit_code: i32,
    pub stdout: TruncatedOutput,
    pub stderr: TruncatedOutput,
}

/// Strip ANSI escape sequences and collapse `\r` progress bar overwrites.
pub fn strip_ansi(input: &str) -> String {
    static ANSI_RE: OnceLock<Regex> = OnceLock::new();
    let re = ANSI_RE.get_or_init(|| {
        Regex::new(r"\x1B(?:\[[0-9;?]*[ -/]*[@-~]|\][^\x07\x1B]*(?:\x07|\x1B\\)|[@-Z\\-_])")
            .unwrap()
    });
    let no_ansi = re.replace_all(input, "");

    // Handle `\r` progress bar overwrites (keep final segment per line)
    let mut cleaned_lines = Vec::new();
    for raw_line in no_ansi.split('\n') {
        let line = raw_line.trim_end_matches('\r');
        if let Some((_, last)) = line.rsplit_once('\r') {
            cleaned_lines.push(last);
        } else {
            cleaned_lines.push(line);
        }
    }
    cleaned_lines.join("\n")
}

/// Smart output truncator (PRD FR-05.6): max 60 lines (first 15 + last 45 lines).
pub fn truncate_output(raw: &str) -> TruncatedOutput {
    let cleaned = strip_ansi(raw);
    let lines: Vec<&str> = cleaned.lines().collect();
    let total_lines = lines.len();

    if total_lines <= MAX_SHELL_LINES {
        return TruncatedOutput {
            text: cleaned,
            total_lines,
            omitted_lines: 0,
            truncated: false,
        };
    }

    let head = &lines[..HEAD_LINES];
    let tail_start = total_lines - TAIL_LINES;
    let tail = &lines[tail_start..];
    let omitted_lines = tail_start - HEAD_LINES;

    let mut out = Vec::with_capacity(MAX_SHELL_LINES + 1);
    out.extend_from_slice(head);
    let marker = format!("... ({omitted_lines} lines omitted) ...");
    out.push(marker.as_str());
    out.extend_from_slice(tail);

    TruncatedOutput {
        text: out.join("\n"),
        total_lines,
        omitted_lines,
        truncated: true,
    }
}

/// Execute a shell command after deterministic `RiskClassifier` validation.
pub async fn run_guarded_command(
    gate: &RiskClassifier,
    command: &str,
    cwd: Option<&Path>,
    user_approved: bool,
    timeout_secs: u64,
) -> Result<ShellExecResult, ShellExecError> {
    let decision = gate.classify(ToolRiskInput::ShellCommand { command });
    match decision.level {
        RiskLevel::Blocked => return Err(ShellExecError::Blocked(decision.reason)),
        RiskLevel::ConfirmRequired if !user_approved => {
            return Err(ShellExecError::ConfirmationRequired(decision.reason));
        }
        _ => {}
    }

    let mut cmd = build_platform_command(command);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let output = tokio::time::timeout(Duration::from_secs(timeout_secs), cmd.output())
        .await
        .map_err(|_| ShellExecError::Timeout(timeout_secs))??;

    let exit_code = output.status.code().unwrap_or(-1);
    let stdout_raw = String::from_utf8_lossy(&output.stdout);
    let stderr_raw = String::from_utf8_lossy(&output.stderr);

    Ok(ShellExecResult {
        exit_code,
        stdout: truncate_output(&stdout_raw),
        stderr: truncate_output(&stderr_raw),
    })
}

fn build_platform_command(command: &str) -> Command {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", command]);
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let bin_dir = std::path::PathBuf::from(local_app)
                .join("RaksakaCode")
                .join("bin");
            let current_path = std::env::var_os("PATH").unwrap_or_default();
            let mut paths = vec![bin_dir];
            paths.extend(std::env::split_paths(&current_path));
            if let Ok(joined) = std::env::join_paths(paths) {
                cmd.env("PATH", joined);
            }
        }
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", command]);
        cmd
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_ansi_and_progress_bars() {
        let raw = "\x1b[31merror[E0308]\x1b[0m: mismatched types\nDownloading 10%\rDownloading 100%\n";
        let clean = strip_ansi(raw);
        assert!(clean.contains("error[E0308]: mismatched types"));
        assert!(clean.contains("Downloading 100%"));
        assert!(!clean.contains("Downloading 10%"));
    }

    #[test]
    fn truncates_to_15_head_and_45_tail() {
        let raw: String = (1..=100).map(|i| format!("line {i}\n")).collect();
        let trunc = truncate_output(&raw);
        assert!(trunc.truncated);
        assert_eq!(trunc.total_lines, 100);
        assert_eq!(trunc.omitted_lines, 40);
        assert!(trunc.text.contains("line 1\n"));
        assert!(trunc.text.contains("line 15\n"));
        assert!(!trunc.text.contains("line 16\n"));
        assert!(trunc.text.contains("... (40 lines omitted) ..."));
        assert!(trunc.text.contains("line 56\n"));
        assert!(trunc.text.contains("line 100"));
    }

    #[tokio::test]
    async fn blocks_dangerous_and_unapproved_commands() {
        let gate = RiskClassifier::new(None);
        let blocked = run_guarded_command(&gate, r"reg delete HKLM\Test", None, true, 5).await;
        assert!(matches!(blocked, Err(ShellExecError::Blocked(_))));

        let unapproved =
            run_guarded_command(&gate, "git push origin main", None, false, 5).await;
        assert!(matches!(
            unapproved,
            Err(ShellExecError::ConfirmationRequired(_))
        ));
    }
}
