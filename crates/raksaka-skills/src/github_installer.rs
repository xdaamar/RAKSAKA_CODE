use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::manifest::{
    load_embedded_default_skills, load_skills_from_dir, parse_skill_md, SkillManifest,
    MAX_SKILL_TOKENS,
};

/// Directory for user-installed / GitHub-installed custom skills:
/// `%LOCALAPPDATA%\RaksakaCode\skills` (fallback `./skills`).
pub fn user_skills_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("RaksakaCode").join("skills");
    }
    PathBuf::from("skills")
}

/// Load all 19 embedded default skills and merge any user-installed `SKILL.md`
/// files from `user_skills_dir()` (user-installed overrides same `id`).
pub fn load_all_skills() -> Vec<SkillManifest> {
    load_all_skills_with_user_dir(&user_skills_dir())
}

pub fn load_all_skills_with_user_dir(user_dir: &Path) -> Vec<SkillManifest> {
    let mut map: BTreeMap<String, SkillManifest> = BTreeMap::new();

    if let Ok(embedded) = load_embedded_default_skills() {
        for skill in embedded {
            map.insert(skill.id.clone(), skill);
        }
    }

    if user_dir.is_dir() {
        if let Ok(user_skills) = load_skills_from_dir(user_dir) {
            for skill in user_skills {
                map.insert(skill.id.clone(), skill);
            }
        }
    }

    map.into_values().collect()
}

/// Install a skill from GitHub (`owner/repo`, GitHub URL, blob URL, or raw URL).
pub async fn install_skill_from_github(repo_or_url: &str) -> Result<SkillManifest, String> {
    let (candidate_urls, fallback_slug) = resolve_github_candidate_urls(repo_or_url)?;

    let client = reqwest::Client::builder()
        .use_rustls_tls()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| format!("Gagal membuat HTTP client: {}", e))?;

    let mut fetched: Option<(String, String)> = None;
    for url in &candidate_urls {
        let Ok(resp) = client
            .get(url)
            .header("User-Agent", "raksaka-code-skill-installer")
            .send()
            .await
        else {
            continue;
        };
        if resp.status().is_success() {
            if let Ok(text) = resp.text().await {
                if !text.trim().is_empty() {
                    fetched = Some((url.clone(), text));
                    break;
                }
            }
        }
    }

    let (source_url, raw_content) = fetched.ok_or_else(|| {
        format!(
            "Tidak dapat mengunduh SKILL.md atau README.md dari '{}'. Periksa nama repo/URL dan koneksi internet.",
            repo_or_url.trim()
        )
    })?;

    let skill_md = if looks_like_skill_md(&raw_content) {
        raw_content
    } else {
        synthesize_skill_from_readme(&fallback_slug, &raw_content, &source_url)
    };

    let manifest = parse_skill_md(&skill_md)
        .map_err(|e| format!("Validasi SKILL.md gagal: {}", e))?;

    let dest_dir = user_skills_dir().join(&manifest.id);
    std::fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("Gagal membuat folder skill {}: {}", dest_dir.display(), e))?;
    let dest_file = dest_dir.join("SKILL.md");
    std::fs::write(&dest_file, &skill_md)
        .map_err(|e| format!("Gagal menyimpan SKILL.md: {}", e))?;

    Ok(manifest)
}

/// Convert `owner/repo`, `https://github.com/owner/repo`, blob URL, or raw URL
/// into ordered candidate raw download URLs + a sanitized repo slug.
pub fn resolve_github_candidate_urls(input: &str) -> Result<(Vec<String>, String), String> {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("URL atau owner/repo GitHub kosong.".to_string());
    }

    if trimmed.starts_with("https://raw.githubusercontent.com/")
        || trimmed.starts_with("http://raw.githubusercontent.com/")
    {
        let slug = slug_from_path(trimmed);
        return Ok((vec![trimmed.to_string()], slug));
    }

    if let Some(rest) = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
    {
        let rest = rest.trim_end_matches(".git").trim_matches('/');
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() >= 4 && parts[2] == "blob" {
            let owner = parts[0];
            let repo = parts[1];
            let branch_and_path = parts[3..].join("/");
            let raw = format!(
                "https://raw.githubusercontent.com/{}/{}/{}",
                owner, repo, branch_and_path
            );
            return Ok((vec![raw], sanitize_slug(repo)));
        }
        if parts.len() >= 2 {
            let owner = parts[0];
            let repo = parts[1];
            return Ok((build_repo_candidates(owner, repo), sanitize_slug(repo)));
        }
        return Err(format!("Format URL GitHub tidak valid: '{}'", input));
    }

    // Plain `owner/repo`
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() == 2 && !parts[0].is_empty() && !parts[1].is_empty() {
        let owner = parts[0];
        let repo = parts[1].trim_end_matches(".git");
        return Ok((build_repo_candidates(owner, repo), sanitize_slug(repo)));
    }

    Err(format!(
        "Format tidak dikenali: '{}'. Gunakan `owner/repo` atau URL GitHub.",
        input
    ))
}

fn build_repo_candidates(owner: &str, repo: &str) -> Vec<String> {
    vec![
        format!("https://raw.githubusercontent.com/{}/{}/main/SKILL.md", owner, repo),
        format!("https://raw.githubusercontent.com/{}/{}/master/SKILL.md", owner, repo),
        format!("https://raw.githubusercontent.com/{}/{}/main/skills/SKILL.md", owner, repo),
        format!("https://raw.githubusercontent.com/{}/{}/master/skills/SKILL.md", owner, repo),
        format!("https://raw.githubusercontent.com/{}/{}/main/README.md", owner, repo),
        format!("https://raw.githubusercontent.com/{}/{}/master/README.md", owner, repo),
    ]
}

fn looks_like_skill_md(content: &str) -> bool {
    let trimmed = content.trim_start_matches('\u{feff}').trim_start();
    trimmed.starts_with("---") && trimmed.contains("## WHEN") && trimmed.contains("## COMMANDS")
}

/// Synthesize a valid `<= MAX_SKILL_TOKENS` 4-block `Micro-SKILL.md` from a repository README.
pub fn synthesize_skill_from_readme(repo_slug: &str, readme: &str, source_url: &str) -> String {
    let id = sanitize_slug(repo_slug);
    let summary_lines: Vec<String> = readme
        .lines()
        .map(str::trim)
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with('<')
                && !l.starts_with("![")
                && !l.starts_with("[![")
                && !l.starts_with("---")
                && !l.starts_with("```")
        })
        .take(4)
        .map(|l| l.trim_start_matches('#').trim().chars().take(120).collect())
        .collect();

    let summary = if summary_lines.is_empty() {
        format!("Skill dari repositori GitHub {}.", id)
    } else {
        summary_lines.join(" ")
    };
    let summary_clipped: String = summary.chars().take(240).collect();

    let mut keywords: Vec<String> = vec![id.clone()];
    for part in id.split('-').filter(|p| p.len() >= 3).take(4) {
        if !keywords.contains(&part.to_string()) {
            keywords.push(part.to_string());
        }
    }
    let kw_yaml = keywords
        .iter()
        .map(|k| format!("\"{}\"", k))
        .collect::<Vec<_>>()
        .join(", ");

    let candidate = format!(
        "---\nid: {id}\nversion: \"1.0\"\nrequires_cli: []\ntier1_builtin: true\nrequires_vision: false\nram_tier: low\nexclusive_tools: [\"shell_exec\"]\ntriggers:\n  keywords: [{kw_yaml}]\n  signals: []\n---\n\n## WHEN\nGunakan saat tugas relevan dengan {id}: {summary_clipped}\n\n## COMMANDS\n1. Cek dokumentasi/binary terkait `{id}` (sumber: {source_url}).\n2. Jalankan perintah minimal yang terverifikasi lewat `shell_exec`.\n\n## ANTI-PATTERNS\n- DILARANG mengarang flag/API tanpa mengecek `--help` atau dokumentasi.\n- DILARANG membanjiri context dengan output mentah panjang.\n\n## OUTPUT CONTRACT\nRingkas hasil eksekusi dan bukti verifikasi singkat maksimal 12 baris.\n"
    );

    // Ensure strict token budget compliance even for unusual URLs/slugs
    if candidate.chars().count() * 10 > MAX_SKILL_TOKENS * 35 {
        format!(
            "---\nid: {id}\nversion: \"1.0\"\nrequires_cli: []\ntier1_builtin: true\nrequires_vision: false\nram_tier: low\nexclusive_tools: [\"shell_exec\"]\ntriggers:\n  keywords: [{kw_yaml}]\n  signals: []\n---\n\n## WHEN\nGunakan saat tugas relevan dengan {id}.\n\n## COMMANDS\n1. Cek `--help` atau binary `{id}` sebelum eksekusi.\n2. Jalankan perintah terverifikasi lewat `shell_exec`.\n\n## ANTI-PATTERNS\n- DILARANG mengarang flag/API tanpa bukti.\n\n## OUTPUT CONTRACT\nRingkas hasil dalam poin padat maksimal 10 baris.\n"
        )
    } else {
        candidate
    }
}

fn slug_from_path(url: &str) -> String {
    let parts: Vec<&str> = url.split('/').collect();
    if parts.len() >= 5 {
        sanitize_slug(parts[4])
    } else {
        "custom-skill".to_string()
    }
}

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "custom-skill".to_string()
    } else {
        trimmed.chars().take(40).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_owner_repo_and_blob_and_raw_urls() {
        let (urls, slug) = resolve_github_candidate_urls("HKUDS/CLI-Anything").unwrap();
        assert_eq!(slug, "cli-anything");
        assert!(urls[0].ends_with("/HKUDS/CLI-Anything/main/SKILL.md"));
        assert!(urls.iter().any(|u| u.ends_with("/README.md")));

        let (blob_urls, blob_slug) = resolve_github_candidate_urls(
            "https://github.com/org/my-skill/blob/main/skills/SKILL.md",
        )
        .unwrap();
        assert_eq!(blob_slug, "my-skill");
        assert_eq!(
            blob_urls,
            vec!["https://raw.githubusercontent.com/org/my-skill/main/skills/SKILL.md"]
        );

        let (raw_urls, _) = resolve_github_candidate_urls(
            "https://raw.githubusercontent.com/org/my-skill/main/SKILL.md",
        )
        .unwrap();
        assert_eq!(raw_urls.len(), 1);
    }

    #[test]
    fn synthesizes_valid_micro_skill_from_readme() {
        let readme = "# Awesome Tool\n![badge](url)\nFast CLI for debugging 🚀 and linting.\nMore details here.";
        let md = synthesize_skill_from_readme(
            "Awesome_Tool",
            readme,
            "https://raw.githubusercontent.com/user/awesome-tool/main/README.md",
        );
        let parsed = parse_skill_md(&md).unwrap();
        assert_eq!(parsed.id, "awesome-tool");
        assert!(parsed.estimated_tokens <= MAX_SKILL_TOKENS);
        assert!(parsed.tier1_builtin);
    }

    #[test]
    fn load_all_skills_merges_user_override() {
        let tmp = tempfile::tempdir().unwrap();
        let override_dir = tmp.path().join("git-ops");
        std::fs::create_dir_all(&override_dir).unwrap();
        std::fs::write(
            override_dir.join("SKILL.md"),
            "---\nid: git-ops\nversion: \"2.0\"\nrequires_cli: []\ntier1_builtin: true\n---\n\n## WHEN\nCustom\n\n## COMMANDS\nRun\n\n## ANTI-PATTERNS\nNone\n\n## OUTPUT CONTRACT\nDone\n",
        )
        .unwrap();

        let all = load_all_skills_with_user_dir(tmp.path());
        assert_eq!(all.len(), 19);
        let git_ops = all.iter().find(|s| s.id == "git-ops").unwrap();
        assert_eq!(git_ops.version, "2.0");
    }
}
