use std::collections::HashMap;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvCheckItem {
    pub key: &'static str,
    pub expected: &'static str,
    pub actual: Option<String>,
    pub satisfied: bool,
    pub source: EnvSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvSource {
    Process,
    WindowsUserRegistry,
    Missing,
}

#[derive(Debug, Clone)]
pub struct EnvCheckReport {
    pub items: Vec<EnvCheckItem>,
}

impl EnvCheckReport {
    pub fn all_satisfied(&self) -> bool {
        self.items.iter().all(|i| i.satisfied)
    }

    pub fn missing_items(&self) -> Vec<&EnvCheckItem> {
        self.items.iter().filter(|i| !i.satisfied).collect()
    }

    /// Generates a PowerShell one-liner for the user to configure missing Windows User Env vars.
    pub fn remediation_powershell(&self) -> Option<String> {
        let missing = self.missing_items();
        if missing.is_empty() {
            return None;
        }
        let cmds: Vec<String> = missing
            .into_iter()
            .map(|item| {
                format!(
                    "[System.Environment]::SetEnvironmentVariable('{}', '{}', 'User')",
                    item.key, item.expected
                )
            })
            .collect();
        Some(cmds.join("; "))
    }
}

pub struct EnvChecker;

impl EnvChecker {
    pub const REQUIRED_VARS: &'static [(&'static str, &'static str)] = &[
        ("OLLAMA_FLASH_ATTENTION", "1"),
        ("OLLAMA_KV_CACHE_TYPE", "q8_0"),
        ("OLLAMA_MAX_LOADED_MODELS", "1"),
        ("OLLAMA_NUM_PARALLEL", "1"),
    ];

    /// Check current process environment and Windows User Registry (`HKCU\Environment`).
    pub fn check_windows_env() -> EnvCheckReport {
        Self::check_with_lookup(
            |key| std::env::var(key).ok(),
            query_windows_user_env,
        )
    }

    /// Deterministic testable check using custom process and user-env lookup closures.
    pub fn check_with_lookup<FP, FU>(process_lookup: FP, user_lookup: FU) -> EnvCheckReport
    where
        FP: Fn(&str) -> Option<String>,
        FU: Fn(&str) -> Option<String>,
    {
        let mut items = Vec::with_capacity(Self::REQUIRED_VARS.len());

        for &(key, expected) in Self::REQUIRED_VARS {
            if let Some(val) = process_lookup(key) {
                let satisfied = val.trim().eq_ignore_ascii_case(expected);
                items.push(EnvCheckItem {
                    key,
                    expected,
                    actual: Some(val),
                    satisfied,
                    source: EnvSource::Process,
                });
            } else if let Some(val) = user_lookup(key) {
                let satisfied = val.trim().eq_ignore_ascii_case(expected);
                items.push(EnvCheckItem {
                    key,
                    expected,
                    actual: Some(val),
                    satisfied,
                    source: EnvSource::WindowsUserRegistry,
                });
            } else {
                items.push(EnvCheckItem {
                    key,
                    expected,
                    actual: None,
                    satisfied: false,
                    source: EnvSource::Missing,
                });
            }
        }

        EnvCheckReport { items }
    }

    pub fn check_from_map(map: &HashMap<&str, &str>) -> EnvCheckReport {
        Self::check_with_lookup(
            |k| map.get(k).map(|v| (*v).to_string()),
            |_| None,
        )
    }
}

/// Apply all 4 recommended Ollama User environment variables via `setx` with `CREATE_NO_WINDOW`.
pub fn apply_ollama_env_optimization(kv_cache_type: &str) -> Result<String, String> {
    let kv = kv_cache_type.trim();
    let kv_val = if kv.eq_ignore_ascii_case("q4_0") {
        "q4_0"
    } else {
        "q8_0"
    };

    let pairs = [
        ("OLLAMA_FLASH_ATTENTION", "1"),
        ("OLLAMA_KV_CACHE_TYPE", kv_val),
        ("OLLAMA_MAX_LOADED_MODELS", "1"),
        ("OLLAMA_NUM_PARALLEL", "1"),
    ];

    #[cfg(windows)]
    {
        for (key, val) in pairs {
            let mut cmd = Command::new("setx");
            cmd.args([key, val]);
            cmd.creation_flags(CREATE_NO_WINDOW);
            let out = cmd.output().map_err(|e| format!("Gagal jalankan setx: {}", e))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(format!("setx {}={} gagal: {}", key, val, err));
            }
        }
        Ok(format!(
            "Berhasil mengatur OLLAMA_FLASH_ATTENTION=1, OLLAMA_KV_CACHE_TYPE={}, OLLAMA_MAX_LOADED_MODELS=1, OLLAMA_NUM_PARALLEL=1. Restart Ollama agar berlaku.",
            kv_val
        ))
    }

    #[cfg(not(windows))]
    {
        let _ = pairs;
        Ok(format!(
            "export OLLAMA_FLASH_ATTENTION=1 OLLAMA_KV_CACHE_TYPE={} OLLAMA_MAX_LOADED_MODELS=1 OLLAMA_NUM_PARALLEL=1",
            kv_val
        ))
    }
}

fn query_windows_user_env(key: &str) -> Option<String> {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("reg");
        cmd.args(["query", r"HKCU\Environment", "/v", key]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let output = cmd.output().ok()?;
        if !output.status.success() {
            return None;
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with(key) {
                // Format: KEY    REG_SZ    VALUE
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 3 {
                    return Some(parts[2..].join(" "));
                }
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_satisfied_when_all_four_match() {
        let mut map = HashMap::new();
        map.insert("OLLAMA_FLASH_ATTENTION", "1");
        map.insert("OLLAMA_KV_CACHE_TYPE", "Q8_0");
        map.insert("OLLAMA_MAX_LOADED_MODELS", "1");
        map.insert("OLLAMA_NUM_PARALLEL", "1");

        let report = EnvChecker::check_from_map(&map);
        assert!(report.all_satisfied());
        assert!(report.missing_items().is_empty());
        assert!(report.remediation_powershell().is_none());
    }

    #[test]
    fn reports_missing_and_mismatched_vars_with_remediation() {
        let mut map = HashMap::new();
        map.insert("OLLAMA_FLASH_ATTENTION", "1");
        map.insert("OLLAMA_KV_CACHE_TYPE", "f16");

        let report = EnvChecker::check_from_map(&map);
        assert!(!report.all_satisfied());
        assert_eq!(report.missing_items().len(), 3);

        let ps = report.remediation_powershell().unwrap();
        assert!(ps.contains("OLLAMA_KV_CACHE_TYPE"));
        assert!(ps.contains("OLLAMA_MAX_LOADED_MODELS"));
        assert!(ps.contains("OLLAMA_NUM_PARALLEL"));
    }

    #[test]
    fn falls_back_to_user_registry_lookup() {
        let report = EnvChecker::check_with_lookup(
            |k| (k == "OLLAMA_FLASH_ATTENTION").then(|| "1".to_string()),
            |k| match k {
                "OLLAMA_KV_CACHE_TYPE" => Some("q8_0".to_string()),
                "OLLAMA_MAX_LOADED_MODELS" => Some("1".to_string()),
                "OLLAMA_NUM_PARALLEL" => Some("1".to_string()),
                _ => None,
            },
        );
        assert!(report.all_satisfied());
        assert_eq!(report.items[0].source, EnvSource::Process);
        assert_eq!(report.items[1].source, EnvSource::WindowsUserRegistry);
    }
}
