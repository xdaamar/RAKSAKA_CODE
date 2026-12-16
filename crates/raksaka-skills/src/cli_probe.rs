use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::manifest::SkillManifest;

pub const PROBED_CLI_TOOLS: &[&str] = &[
    "agent-browser",
    "xh",
    "sg",
    "ast-grep",
    "semgrep",
    "ctx7",
    "duckdb",
    "git",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliToolStatus {
    Available(PathBuf),
    Missing,
}

impl CliToolStatus {
    pub fn is_available(&self) -> bool {
        matches!(self, Self::Available(_))
    }
}

#[derive(Debug, Clone)]
pub struct CliProbeReport {
    pub tools: HashMap<String, CliToolStatus>,
}

impl CliProbeReport {
    pub fn is_cli_available(&self, name: &str) -> bool {
        if name == "sg" || name == "ast-grep" {
            return self.tools.get("sg").is_some_and(CliToolStatus::is_available)
                || self
                    .tools
                    .get("ast-grep")
                    .is_some_and(CliToolStatus::is_available);
        }
        self.tools.get(name).is_some_and(CliToolStatus::is_available)
    }
}

#[derive(Debug, Clone)]
pub struct SkillAvailabilityInfo {
    pub skill_id: String,
    pub available: bool,
    pub tier1_builtin: bool,
    pub missing_clis: Vec<String>,
}

/// Probe Windows `PATH` for `agent-browser`, `xh`, `sg`/`ast-grep`, `semgrep`, `ctx7`, `duckdb`, `git`.
pub fn probe_all_clis() -> CliProbeReport {
    probe_with_finder(find_in_windows_path)
}

pub fn probe_with_finder<F>(finder: F) -> CliProbeReport
where
    F: Fn(&str) -> Option<PathBuf>,
{
    let mut tools = HashMap::with_capacity(PROBED_CLI_TOOLS.len());
    for &bin in PROBED_CLI_TOOLS {
        let status = match finder(bin) {
            Some(path) => CliToolStatus::Available(path),
            None => CliToolStatus::Missing,
        };
        tools.insert(bin.to_string(), status);
    }
    CliProbeReport { tools }
}

/// Evaluate each skill's runtime availability:
/// - `tier1_builtin` skills (e.g. `web-client` via built-in Rust `reqwest`) remain `Available` even if Tier-2 CLI is missing.
/// - Vision skills require `vision_supported == true`.
/// - Non-tier1 skills require all `requires_cli` binaries to be present in `PATH`.
pub fn probe_skills_availability(
    manifests: &[SkillManifest],
    cli_report: &CliProbeReport,
    vision_supported: bool,
) -> (HashMap<String, bool>, Vec<SkillAvailabilityInfo>) {
    let mut avail_map = HashMap::with_capacity(manifests.len());
    let mut details = Vec::with_capacity(manifests.len());

    for m in manifests {
        let missing_clis: Vec<String> = m
            .requires_cli
            .iter()
            .filter(|cli| !cli_report.is_cli_available(cli))
            .cloned()
            .collect();

        let vision_ok = !m.requires_vision || vision_supported;
        let cli_ok = m.tier1_builtin || missing_clis.is_empty();
        let available = vision_ok && cli_ok;

        avail_map.insert(m.id.clone(), available);
        details.push(SkillAvailabilityInfo {
            skill_id: m.id.clone(),
            available,
            tier1_builtin: m.tier1_builtin,
            missing_clis,
        });
    }

    (avail_map, details)
}

fn find_in_windows_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    let pathext_var = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
    let exts: Vec<String> = pathext_var
        .split(';')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect();

    for dir in std::env::split_paths(&path_var) {
        if let Some(found) = check_dir_for_bin(&dir, bin, &exts) {
            return Some(found);
        }
    }
    None
}

fn check_dir_for_bin(dir: &Path, bin: &str, exts: &[String]) -> Option<PathBuf> {
    let direct = dir.join(bin);
    if direct.is_file() {
        return Some(direct);
    }
    for ext in exts {
        let candidate = dir.join(format!("{}{}", bin, ext));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::parse_skill_md;

    #[test]
    fn web_client_tier1_remains_available_when_agent_browser_missing() {
        let web_skill = parse_skill_md(include_str!("../../../skills/web-client/SKILL.md")).unwrap();
        let sec_skill = parse_skill_md(include_str!("../../../skills/sec-audit/SKILL.md")).unwrap();
        let vis_skill = parse_skill_md(include_str!("../../../skills/visual-inspector/SKILL.md")).unwrap();

        let report = probe_with_finder(|bin| {
            if bin == "git" {
                Some(PathBuf::from(r"C:\Program Files\Git\cmd\git.exe"))
            } else {
                None
            }
        });

        let (map, details) =
            probe_skills_availability(&[web_skill, sec_skill, vis_skill], &report, false);

        assert_eq!(map.get("web-client"), Some(&true));
        assert_eq!(map.get("sec-audit"), Some(&false));
        assert_eq!(map.get("visual-inspector"), Some(&false));

        let web_info = details.iter().find(|d| d.skill_id == "web-client").unwrap();
        assert_eq!(web_info.missing_clis, vec!["agent-browser".to_string()]);
    }

    #[test]
    fn sg_or_ast_grep_satisfies_structural_code() {
        let report = probe_with_finder(|bin| {
            (bin == "ast-grep").then(|| PathBuf::from(r"C:\tools\ast-grep.exe"))
        });
        assert!(report.is_cli_available("sg"));
        assert!(report.is_cli_available("ast-grep"));
        assert!(!report.is_cli_available("semgrep"));
    }
}
