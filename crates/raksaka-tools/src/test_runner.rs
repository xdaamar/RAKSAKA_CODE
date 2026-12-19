use crate::shell_exec::truncate_output;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectedRunner {
    Cargo,
    Npm,
    Pytest,
    Go,
}

impl DetectedRunner {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Cargo => "cargo test",
            Self::Npm => "npm test",
            Self::Pytest => "pytest",
            Self::Go => "go test",
        }
    }
}

/// Auto-detect the project's test runner from workspace manifest files.
pub fn detect_test_runner(root: &Path) -> Option<DetectedRunner> {
    if root.join("Cargo.toml").exists() {
        Some(DetectedRunner::Cargo)
    } else if root.join("package.json").exists() {
        Some(DetectedRunner::Npm)
    } else if root.join("pyproject.toml").exists()
        || root.join("pytest.ini").exists()
        || root.join("requirements.txt").exists()
    {
        Some(DetectedRunner::Pytest)
    } else if root.join("go.mod").exists() {
        Some(DetectedRunner::Go)
    } else {
        None
    }
}

/// Run the detected project test suite (`CREATE_NO_WINDOW`) with optional filter,
/// returning a concise pass/fail summary capped at 60 lines.
pub async fn run_project_tests(root: &Path, filter: Option<&str>) -> Result<String, String> {
    let runner = detect_test_runner(root).ok_or_else(|| {
        format!(
            "Tidak dapat mendeteksi test runner di {} (tidak ada Cargo.toml/package.json/pyproject.toml/go.mod).",
            root.display()
        )
    })?;

    let mut cmd = build_runner_command(runner, filter);
    cmd.current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let output = tokio::time::timeout(Duration::from_secs(120), cmd.output())
        .await
        .map_err(|_| format!("{} timeout setelah 120s", runner.as_str()))?
        .map_err(|e| format!("Gagal menjalankan {}: {e}", runner.as_str()))?;

    let code = output.status.code().unwrap_or(-1);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let trunc = truncate_output(&combined);
    let status = if code == 0 { "PASS" } else { "FAIL" };

    Ok(format!(
        "[test-runner] {} -> {status} (exit={code})\n{}",
        runner.as_str(),
        trunc.text
    ))
}

fn build_runner_command(runner: DetectedRunner, filter: Option<&str>) -> Command {
    let flt = filter.map(str::trim).filter(|s| !s.is_empty());
    #[cfg(windows)]
    let cmd = {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = match runner {
            DetectedRunner::Cargo => {
                let mut x = Command::new("cargo");
                x.arg("test");
                if let Some(f) = flt {
                    x.arg(f);
                }
                x
            }
            DetectedRunner::Npm => {
                let mut x = Command::new("cmd.exe");
                x.args(["/C", "npm", "test"]);
                if let Some(f) = flt {
                    x.args(["--", f]);
                }
                x
            }
            DetectedRunner::Pytest => {
                let mut x = Command::new("pytest");
                x.arg("-q");
                if let Some(f) = flt {
                    x.args(["-k", f]);
                }
                x
            }
            DetectedRunner::Go => {
                let mut x = Command::new("go");
                x.args(["test", "./..."]);
                if let Some(f) = flt {
                    x.args(["-run", f]);
                }
                x
            }
        };
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };
    #[cfg(not(windows))]
    let cmd = match runner {
        DetectedRunner::Cargo => {
            let mut x = Command::new("cargo");
            x.arg("test");
            if let Some(f) = flt {
                x.arg(f);
            }
            x
        }
        DetectedRunner::Npm => {
            let mut x = Command::new("npm");
            x.arg("test");
            if let Some(f) = flt {
                x.args(["--", f]);
            }
            x
        }
        DetectedRunner::Pytest => {
            let mut x = Command::new("pytest");
            x.arg("-q");
            if let Some(f) = flt {
                x.args(["-k", f]);
            }
            x
        }
        DetectedRunner::Go => {
            let mut x = Command::new("go");
            x.args(["test", "./..."]);
            if let Some(f) = flt {
                x.args(["-run", f]);
            }
            x
        }
    };
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn detects_runner_from_manifests() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("raksaka_test_runner_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(detect_test_runner(&dir), None);

        fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        assert_eq!(detect_test_runner(&dir), Some(DetectedRunner::Cargo));
        let _ = fs::remove_file(dir.join("Cargo.toml"));

        fs::write(dir.join("package.json"), "{}").unwrap();
        assert_eq!(detect_test_runner(&dir), Some(DetectedRunner::Npm));
        let _ = fs::remove_dir_all(&dir);
    }
}
