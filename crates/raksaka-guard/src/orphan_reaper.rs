use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Outcome of cleaning up the `agent-browser` Chromium daemon on Pause/Break/Shutdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReapResult {
    pub command_invoked: bool,
    pub exited_cleanly: bool,
    pub detail: String,
}

/// Cleanly closes any `agent-browser` Chromium daemon (FR-07.3 / NFR-04) without flashing a CMD window.
pub fn reap_agent_browser() -> ReapResult {
    reap_agent_browser_with_bin("agent-browser")
}

/// Testable helper allowing a custom binary name/path.
pub fn reap_agent_browser_with_bin(bin: &str) -> ReapResult {
    let mut cmd = Command::new(bin);
    cmd.arg("close");

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    match cmd.output() {
        Ok(out) => {
            let success = out.status.success();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let detail = if !stderr.is_empty() {
                stderr
            } else if !stdout.is_empty() {
                stdout
            } else if success {
                "agent-browser closed cleanly".into()
            } else {
                format!("agent-browser close exited with status {}", out.status)
            };
            ReapResult {
                command_invoked: true,
                exited_cleanly: success,
                detail,
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => ReapResult {
            command_invoked: false,
            exited_cleanly: true,
            detail: format!("{bin} not found in PATH; nothing to reap"),
        },
        Err(e) => ReapResult {
            command_invoked: false,
            exited_cleanly: false,
            detail: format!("failed to invoke {bin} close: {e}"),
        },
    }
}
