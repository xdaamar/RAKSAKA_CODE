use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

pub const MAX_SKILL_TOKENS: usize = 450;

#[derive(Debug, Error)]
pub enum ManifestError {
    #[error("I/O error reading skill manifest: {0}")]
    Io(#[from] std::io::Error),

    #[error("Missing YAML frontmatter delimiters (`---`)")]
    MissingFrontmatter,

    #[error("Invalid YAML frontmatter: {0}")]
    InvalidYaml(#[from] serde_yaml::Error),

    #[error("Skill `{id}` missing required block `## {block}`")]
    MissingBlock { id: String, block: &'static str },

    #[error("Skill `{id}` block `## {block}` is empty")]
    EmptyBlock { id: String, block: &'static str },

    #[error("Skill `{id}` exceeds token budget: {tokens} > {MAX_SKILL_TOKENS}")]
    TokenBudgetExceeded { id: String, tokens: usize },
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillTriggers {
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub signals: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FrontmatterYaml {
    pub id: String,
    pub version: String,
    #[serde(default)]
    pub requires_cli: Vec<String>,
    #[serde(default)]
    pub tier1_builtin: bool,
    #[serde(default)]
    pub requires_vision: bool,
    #[serde(default = "default_ram_tier")]
    pub ram_tier: String,
    #[serde(default)]
    pub exclusive_tools: Vec<String>,
    #[serde(default)]
    pub triggers: SkillTriggers,
    #[serde(default)]
    pub cleanup_on_pause: Option<String>,
}

fn default_ram_tier() -> String {
    "low".to_string()
}

#[derive(Debug, Clone)]
pub struct SkillManifest {
    pub id: String,
    pub version: String,
    pub requires_cli: Vec<String>,
    pub tier1_builtin: bool,
    pub requires_vision: bool,
    pub ram_tier: String,
    pub exclusive_tools: Vec<String>,
    pub triggers: SkillTriggers,
    pub cleanup_on_pause: Option<String>,
    pub when_block: String,
    pub commands_block: String,
    pub anti_patterns_block: String,
    pub output_contract_block: String,
    pub raw_body: String,
    pub estimated_tokens: usize,
}

/// Conservative token estimator for mixed Indonesian/English/code Micro-SKILLs (~3.5 chars/token).
pub fn estimate_tokens(text: &str) -> usize {
    let chars = text.chars().count();
    if chars == 0 {
        0
    } else {
        (chars * 10).div_ceil(35)
    }
}

pub fn parse_skill_md(content: &str) -> Result<SkillManifest, ManifestError> {
    let (yaml_str, body) = split_frontmatter(content)?;
    let fm: FrontmatterYaml = serde_yaml::from_str(yaml_str)?;

    let blocks = extract_h2_blocks(body);
    let when_block = require_block(&fm.id, &blocks, "WHEN")?;
    let commands_block = require_block(&fm.id, &blocks, "COMMANDS")?;
    let anti_patterns_block = require_block(&fm.id, &blocks, "ANTI-PATTERNS")?;
    let output_contract_block = require_block(&fm.id, &blocks, "OUTPUT CONTRACT")?;

    let estimated_tokens = estimate_tokens(content);
    if estimated_tokens > MAX_SKILL_TOKENS {
        return Err(ManifestError::TokenBudgetExceeded {
            id: fm.id,
            tokens: estimated_tokens,
        });
    }

    Ok(SkillManifest {
        id: fm.id,
        version: fm.version,
        requires_cli: fm.requires_cli,
        tier1_builtin: fm.tier1_builtin,
        requires_vision: fm.requires_vision,
        ram_tier: fm.ram_tier,
        exclusive_tools: fm.exclusive_tools,
        triggers: fm.triggers,
        cleanup_on_pause: fm.cleanup_on_pause,
        when_block,
        commands_block,
        anti_patterns_block,
        output_contract_block,
        raw_body: body.trim().to_string(),
        estimated_tokens,
    })
}

pub fn load_skills_from_dir(skills_dir: &Path) -> Result<Vec<SkillManifest>, ManifestError> {
    let mut manifests = Vec::new();
    for entry in std::fs::read_dir(skills_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            let skill_file = path.join("SKILL.md");
            if skill_file.is_file() {
                let raw = std::fs::read_to_string(&skill_file)?;
                manifests.push(parse_skill_md(&raw)?);
            }
        }
    }
    manifests.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(manifests)
}

const EMBEDDED_DEFAULT_SKILLS: &[&str] = &[
    include_str!("../../../skills/anti-slop-craft/SKILL.md"),
    include_str!("../../../skills/cli-anything/SKILL.md"),
    include_str!("../../../skills/code-intelligence/SKILL.md"),
    include_str!("../../../skills/dependency-audit/SKILL.md"),
    include_str!("../../../skills/git-ops/SKILL.md"),
    include_str!("../../../skills/github-ops/SKILL.md"),
    include_str!("../../../skills/live-docs/SKILL.md"),
    include_str!("../../../skills/local-data/SKILL.md"),
    include_str!("../../../skills/memory-graph/SKILL.md"),
    include_str!("../../../skills/perf-profiler/SKILL.md"),
    include_str!("../../../skills/playwright-browser/SKILL.md"),
    include_str!("../../../skills/python-uv-ruff/SKILL.md"),
    include_str!("../../../skills/sec-audit/SKILL.md"),
    include_str!("../../../skills/spec-verify/SKILL.md"),
    include_str!("../../../skills/structural-code/SKILL.md"),
    include_str!("../../../skills/systematic-debug/SKILL.md"),
    include_str!("../../../skills/test-runner/SKILL.md"),
    include_str!("../../../skills/visual-inspector/SKILL.md"),
    include_str!("../../../skills/web-client/SKILL.md"),
];

/// Load all 19 default MECE skills embedded directly into the binary via `include_str!`.
/// Ensures standalone `raksaka.exe` works without an external `skills/` directory.
pub fn load_embedded_default_skills() -> Result<Vec<SkillManifest>, ManifestError> {
    let mut manifests = Vec::with_capacity(EMBEDDED_DEFAULT_SKILLS.len());
    for raw in EMBEDDED_DEFAULT_SKILLS {
        manifests.push(parse_skill_md(raw)?);
    }
    manifests.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(manifests)
}

fn split_frontmatter(content: &str) -> Result<(&str, &str), ManifestError> {
    let trimmed = content.trim_start_matches('\u{feff}');
    let rest = trimmed
        .strip_prefix("---")
        .ok_or(ManifestError::MissingFrontmatter)?;
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))
        .ok_or(ManifestError::MissingFrontmatter)?;

    if let Some(idx) = rest.find("\n---") {
        let yaml = &rest[..idx];
        let after = &rest[idx + 4..];
        let body = after
            .strip_prefix("\r\n")
            .or_else(|| after.strip_prefix('\n'))
            .unwrap_or(after);
        Ok((yaml, body))
    } else {
        Err(ManifestError::MissingFrontmatter)
    }
}

fn extract_h2_blocks(body: &str) -> HashMap<String, String> {
    let mut blocks = HashMap::new();
    let mut current_heading: Option<String> = None;
    let mut current_lines: Vec<&str> = Vec::new();

    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("## ") {
            if let Some(prev) = current_heading.take() {
                blocks.insert(prev, current_lines.join("\n").trim().to_string());
                current_lines.clear();
            }
            current_heading = Some(heading.trim().to_ascii_uppercase());
        } else if current_heading.is_some() {
            current_lines.push(line);
        }
    }

    if let Some(prev) = current_heading {
        blocks.insert(prev, current_lines.join("\n").trim().to_string());
    }

    blocks
}

fn require_block(
    id: &str,
    blocks: &HashMap<String, String>,
    name: &'static str,
) -> Result<String, ManifestError> {
    let content = blocks.get(name).ok_or_else(|| ManifestError::MissingBlock {
        id: id.to_string(),
        block: name,
    })?;
    if content.trim().is_empty() {
        return Err(ManifestError::EmptyBlock {
            id: id.to_string(),
            block: name,
        });
    }
    Ok(content.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn loads_and_validates_all_nineteen_workspace_skills() {
        let workspace_skills = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("skills");
        let skills = load_skills_from_dir(&workspace_skills).unwrap();
        assert_eq!(skills.len(), 19, "Expected 19 MECE default skills");

        for skill in &skills {
            assert!(
                skill.estimated_tokens <= MAX_SKILL_TOKENS,
                "Skill {} exceeded 450 tokens: {}",
                skill.id,
                skill.estimated_tokens
            );
            assert!(!skill.when_block.is_empty());
            assert!(!skill.commands_block.is_empty());
            assert!(!skill.anti_patterns_block.is_empty());
            assert!(!skill.output_contract_block.is_empty());
        }
    }

    #[test]
    fn loads_and_validates_all_nineteen_embedded_skills() {
        let skills = load_embedded_default_skills().unwrap();
        assert_eq!(skills.len(), 19, "Expected 19 embedded default skills");
        for skill in &skills {
            assert!(
                skill.estimated_tokens <= MAX_SKILL_TOKENS,
                "Embedded skill {} exceeded 450 tokens: {}",
                skill.id,
                skill.estimated_tokens
            );
        }
    }

    #[test]
    fn rejects_missing_required_block() {
        let bad = "---\nid: demo\nversion: \"1.0\"\n---\n\n## WHEN\nAlways\n\n## COMMANDS\nRun\n\n## ANTI-PATTERNS\nNone\n";
        let err = parse_skill_md(bad).unwrap_err();
        assert!(matches!(
            err,
            ManifestError::MissingBlock {
                block: "OUTPUT CONTRACT",
                ..
            }
        ));
    }

    #[test]
    fn rejects_over_450_token_skill() {
        let filler = "word ".repeat(500);
        let huge = format!(
            "---\nid: huge\nversion: \"1.0\"\n---\n\n## WHEN\n{filler}\n\n## COMMANDS\nRun\n\n## ANTI-PATTERNS\nNone\n\n## OUTPUT CONTRACT\nDone\n"
        );
        let err = parse_skill_md(&huge).unwrap_err();
        assert!(matches!(err, ManifestError::TokenBudgetExceeded { .. }));
    }
}
