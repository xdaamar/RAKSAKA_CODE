use crate::events::{AuditStatus, SkillAuditResult};
use std::collections::BTreeSet;

const HEADER_PREFIX: &str = "SKILL YANG DIPAKAI:";

/// Verifies that the LLM's `SKILL YANG DIPAKAI:` header matches the skills
/// actually routed and executed by the Rust engine (PRD FR-03.5).
pub struct SkillAuditVerifier;

impl SkillAuditVerifier {
    pub fn verify(response_text: &str, actual_skills: &[String]) -> SkillAuditResult {
        let actual_set: BTreeSet<String> = actual_skills
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let actual_by_engine: Vec<String> = actual_set.iter().cloned().collect();

        let Some(reported) = parse_skill_header(response_text) else {
            let display_actual = if actual_by_engine.is_empty() {
                vec!["Direct (Tanpa Skill)".to_string()]
            } else {
                actual_by_engine
            };
            return SkillAuditResult {
                reported_by_llm: Vec::new(),
                actual_by_engine: display_actual,
                status: AuditStatus::MissingHeader,
            };
        };

        let reported_set: BTreeSet<String> = reported
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let reported_by_llm: Vec<String> = reported_set.iter().cloned().collect();

        let status = if reported_set == actual_set {
            AuditStatus::Verified
        } else {
            AuditStatus::Mismatch
        };

        let display_actual = if actual_by_engine.is_empty() {
            vec!["Direct (Tanpa Skill)".to_string()]
        } else {
            actual_by_engine
        };

        SkillAuditResult {
            reported_by_llm,
            actual_by_engine: display_actual,
            status,
        }
    }

    pub fn format_badge(result: &SkillAuditResult) -> String {
        match result.status {
            AuditStatus::Verified => "[✓ Terverifikasi Engine]".to_string(),
            AuditStatus::Mismatch | AuditStatus::MissingHeader => {
                if result.actual_by_engine.is_empty() {
                    "[⚠ Aktual Engine: Direct (Tanpa Skill)]".to_string()
                } else {
                    format!(
                        "[⚠ Aktual Engine: {}]",
                        result.actual_by_engine.join(", ")
                    )
                }
            }
        }
    }
}

/// Parse `SKILL YANG DIPAKAI: ...` from the response text (skipping leading blank lines).
pub fn parse_skill_header(response_text: &str) -> Option<Vec<String>> {
    for line in response_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Check case-insensitively on the prefix without unsafe byte-index slicing
        if let Some(prefix) = trimmed.get(..HEADER_PREFIX.len()) {
            if prefix.eq_ignore_ascii_case(HEADER_PREFIX) {
                let rest = trimmed.get(HEADER_PREFIX.len()..).unwrap_or("").trim();
                let rest_lower = rest.to_ascii_lowercase();
                if rest.is_empty()
                    || rest_lower == "tidak ada (direct)"
                    || rest_lower == "tidak ada"
                    || rest_lower == "tidak ada skill"
                    || rest_lower == "direct"
                    || rest_lower == "direct (tanpa skill)"
                    || rest_lower == "tanpa skill"
                    || rest_lower == "none"
                    || rest == "-"
                {
                    return Some(Vec::new());
                }
                let skills = rest
                    .split(',')
                    .map(|s| s.trim().trim_matches('`').to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                return Some(skills);
            }
        }
        // Only inspect the first non-empty line per PRD FR-03.3
        return None;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_matching_skills() {
        let resp = "SKILL YANG DIPAKAI: systematic-debug, git-ops\n\nIni analisisnya, Tuan Damar.";
        let actual = vec!["git-ops".to_string(), "systematic-debug".to_string()];
        let res = SkillAuditVerifier::verify(resp, &actual);
        assert_eq!(res.status, AuditStatus::Verified);
        assert_eq!(SkillAuditVerifier::format_badge(&res), "[✓ Terverifikasi Engine]");
    }

    #[test]
    fn verifies_direct_no_skills() {
        let resp = "SKILL YANG DIPAKAI: Tidak Ada (Direct)\n\nHalo Tuan Damar!";
        let res = SkillAuditVerifier::verify(resp, &[]);
        assert_eq!(res.status, AuditStatus::Verified);
    }

    #[test]
    fn detects_mismatch_and_missing_header() {
        let mismatch_resp = "SKILL YANG DIPAKAI: web-client\n\nDone.";
        let res = SkillAuditVerifier::verify(mismatch_resp, &["sec-audit".to_string()]);
        assert_eq!(res.status, AuditStatus::Mismatch);
        assert_eq!(
            SkillAuditVerifier::format_badge(&res),
            "[⚠ Aktual Engine: sec-audit]"
        );

        let missing_resp = "Langsung jawab tanpa header.";
        let res2 = SkillAuditVerifier::verify(missing_resp, &[]);
        assert_eq!(res2.status, AuditStatus::MissingHeader);
        assert_eq!(
            SkillAuditVerifier::format_badge(&res2),
            "[⚠ Aktual Engine: Direct (Tanpa Skill)]"
        );
    }

    #[test]
    fn emoji_and_unicode_never_panic_on_header_parse() {
        let cases = [
            "😎🔥🚀✅🧠⚡📌🇮🇩",
            "👨‍💻Halo, ada yang bisa dibantu?",
            "SKILL YANG DIPAKAI: 😎🔥🚀",
            "SKILL YANG DIPAKAI: `live-docs`, `sec-audit`\n\nSiap! ✅",
            "🚀🚀🚀 SKILL YANG DIPAKAI: web-client",
        ];
        for c in cases {
            let _ = SkillAuditVerifier::verify(c, &[]);
            let _ = SkillAuditVerifier::verify(c, &["live-docs".to_string()]);
        }
        let parsed = parse_skill_header("SKILL YANG DIPAKAI: 😎🔥🚀").unwrap();
        assert_eq!(parsed, vec!["😎🔥🚀"]);
    }
}
