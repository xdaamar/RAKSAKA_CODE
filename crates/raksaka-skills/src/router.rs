use std::collections::{HashMap, HashSet};
use std::time::Instant;
use thiserror::Error;

use crate::manifest::SkillManifest;

pub const CORE_TOOLS: &[&str] = &["read_range", "apply_patch", "search_code", "activate_skill"];
pub const MAX_ACTIVE_SKILLS: usize = 2;
pub const MAX_TOOLS_PER_TURN: usize = 6;
pub const ROUTE_SCORE_THRESHOLD: f64 = 2.0;

#[derive(Debug, Error)]
pub enum RouterError {
    #[error("Unknown skill `{0}`")]
    UnknownSkill(String),

    #[error("Skill `{0}` is currently unavailable (missing CLI or vision capability)")]
    SkillUnavailable(String),
}

#[derive(Debug, Clone)]
pub struct SkillMatchScore {
    pub skill_id: String,
    pub signal_score: f64,
    pub keyword_score: f64,
    pub bm25_score: f64,
    pub total_score: f64,
}

#[derive(Debug, Clone)]
pub struct RouteDecision {
    pub active_skills: Vec<String>,
    pub allowed_tools: Vec<String>,
    pub scores: Vec<SkillMatchScore>,
    pub latency_us: u128,
}

#[derive(Debug, Clone)]
struct IndexedSkill {
    manifest: SkillManifest,
    term_freqs: HashMap<String, usize>,
    doc_len: usize,
}

#[derive(Debug, Clone)]
pub struct SkillRouter {
    skills: Vec<IndexedSkill>,
    idf: HashMap<String, f64>,
    avg_doc_len: f64,
}

impl SkillRouter {
    pub fn new(manifests: Vec<SkillManifest>) -> Self {
        let mut docs = Vec::with_capacity(manifests.len());
        let mut doc_freq: HashMap<String, usize> = HashMap::new();
        let mut total_len = 0usize;

        for manifest in manifests {
            let mut text = String::new();
            text.push_str(&manifest.id);
            text.push(' ');
            for kw in &manifest.triggers.keywords {
                text.push_str(kw);
                text.push(' ');
            }
            text.push_str(&manifest.when_block);
            text.push(' ');
            text.push_str(&manifest.commands_block);

            let tokens = tokenize(&text);
            let doc_len = tokens.len().max(1);
            total_len += doc_len;

            let mut term_freqs = HashMap::new();
            let mut seen_in_doc = HashSet::new();
            for tok in tokens {
                *term_freqs.entry(tok.clone()).or_insert(0) += 1;
                if seen_in_doc.insert(tok.clone()) {
                    *doc_freq.entry(tok).or_insert(0) += 1;
                }
            }

            docs.push(IndexedSkill {
                manifest,
                term_freqs,
                doc_len,
            });
        }

        let n = docs.len() as f64;
        let avg_doc_len = if docs.is_empty() {
            1.0
        } else {
            total_len as f64 / n
        };

        let mut idf = HashMap::with_capacity(doc_freq.len());
        for (term, df) in doc_freq {
            let df_f = df as f64;
            let val = ((n - df_f + 0.5) / (df_f + 0.5) + 1.0).ln();
            idf.insert(term, val.max(0.0));
        }

        Self {
            skills: docs,
            idf,
            avg_doc_len,
        }
    }

    pub fn manifests(&self) -> impl Iterator<Item = &SkillManifest> {
        self.skills.iter().map(|s| &s.manifest)
    }

    /// Compact 1-line catalog of all loaded skills: `id(short_desc_max_45_chars), ...`
    pub fn compact_catalog_index(&self) -> String {
        self.skills
            .iter()
            .map(|s| {
                let first_line = s
                    .manifest
                    .when_block
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim();
                let short_desc: String = first_line.chars().take(45).collect();
                format!("{}({})", s.manifest.id, short_desc)
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Exact lookup by skill `id` (case-insensitive).
    pub fn get_skill(&self, id: &str) -> Option<&SkillManifest> {
        self.skills
            .iter()
            .find(|s| s.manifest.id.eq_ignore_ascii_case(id))
            .map(|s| &s.manifest)
    }

    /// Hot-add or update a skill in the router and rebuild the BM25 index.
    pub fn upsert_skill(&mut self, skill: SkillManifest) {
        let mut manifests: Vec<SkillManifest> = self
            .skills
            .drain(..)
            .map(|s| s.manifest)
            .filter(|m| !m.id.eq_ignore_ascii_case(&skill.id))
            .collect();
        manifests.push(skill);
        manifests.sort_by(|a, b| a.id.cmp(&b.id));
        *self = Self::new(manifests);
    }

    /// Score `thinking_text` against skills NOT in `already_active` (matching explicit
    /// skill ID mentions OR high trigger/BM25 score) and return up to `max_extra` skills.
    pub fn route_from_thinking(
        &self,
        thinking_text: &str,
        already_active: &[String],
        max_extra: usize,
    ) -> Vec<SkillManifest> {
        if max_extra == 0 || thinking_text.trim().is_empty() {
            return Vec::new();
        }
        let lower = thinking_text.to_ascii_lowercase();
        let query_tokens = tokenize(&lower);
        let active_set: HashSet<String> = already_active
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();

        let mut scored: Vec<(f64, &SkillManifest)> = Vec::new();
        for indexed in &self.skills {
            let id_lower = indexed.manifest.id.to_ascii_lowercase();
            if active_set.contains(&id_lower) {
                continue;
            }
            let explicit_mention = lower.contains(&id_lower);
            let kw_hits = indexed
                .manifest
                .triggers
                .keywords
                .iter()
                .filter(|kw| {
                    let kw_l = kw.to_ascii_lowercase();
                    !kw_l.is_empty() && lower.contains(&kw_l)
                })
                .count();
            let bm25 = self.bm25_score(indexed, &query_tokens);
            let total = if explicit_mention { 5.0 } else { 0.0 }
                + (1.5 * (kw_hits as f64).min(2.0))
                + bm25;
            if explicit_mention || total >= ROUTE_SCORE_THRESHOLD {
                scored.push((total, &indexed.manifest));
            }
        }

        scored.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.id.cmp(&b.1.id))
        });

        scored
            .into_iter()
            .take(max_extra)
            .map(|(_, m)| m.clone())
            .collect()
    }

    /// Hybrid Deterministic + BM25 Pre-Router (< 2 ms):
    /// `Score = (3.0 * SignalMatch) + (1.5 * KeywordMatch) + (1.0 * BM25)`
    /// Threshold `>= 2.0`, Hard Cap `<= 2` active skills & `<= 6` tools per turn.
    pub fn route(
        &self,
        prompt: &str,
        signals: &[String],
        availability: &HashMap<String, bool>,
    ) -> RouteDecision {
        let started = Instant::now();
        let prompt_lower = prompt.to_ascii_lowercase();
        let query_tokens = tokenize(&prompt_lower);
        let signal_set: HashSet<&str> = signals.iter().map(String::as_str).collect();

        let mut candidates = Vec::new();

        for indexed in &self.skills {
            let is_avail = availability.get(&indexed.manifest.id).copied().unwrap_or(true);
            if !is_avail {
                continue;
            }

            let signal_match = if indexed
                .manifest
                .triggers
                .signals
                .iter()
                .any(|sig| signal_set.contains(sig.as_str()))
            {
                1.0
            } else {
                0.0
            };

            let keyword_hits = indexed
                .manifest
                .triggers
                .keywords
                .iter()
                .filter(|kw| {
                    let kw_l = kw.to_ascii_lowercase();
                    !kw_l.is_empty() && prompt_lower.contains(&kw_l)
                })
                .count();
            // Cap keyword_match at 2.0 so single keyword alone (1.5) doesn't bypass threshold without BM25 or 2nd keyword,
            // while 2+ keywords (3.0) or 1 keyword + BM25 (>= 2.0) passes cleanly.
            let keyword_match = (keyword_hits as f64).min(2.0);

            let bm25 = self.bm25_score(indexed, &query_tokens);
            let total_score = (3.0 * signal_match) + (1.5 * keyword_match) + (1.0 * bm25);

            if total_score >= ROUTE_SCORE_THRESHOLD {
                candidates.push(SkillMatchScore {
                    skill_id: indexed.manifest.id.clone(),
                    signal_score: signal_match,
                    keyword_score: keyword_match,
                    bm25_score: bm25,
                    total_score,
                });
            }
        }

        candidates.sort_by(|a, b| {
            b.total_score
                .partial_cmp(&a.total_score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.skill_id.cmp(&b.skill_id))
        });

        let active_skills: Vec<String> = candidates
            .iter()
            .take(MAX_ACTIVE_SKILLS)
            .map(|c| c.skill_id.clone())
            .collect();

        let allowed_tools = self.prune_tools_for_skills(&active_skills);
        let latency_us = started.elapsed().as_micros();

        RouteDecision {
            active_skills,
            allowed_tools,
            scores: candidates,
            latency_us,
        }
    }

    /// On-Demand Escape Hatch (`activate_skill` tool): validates availability & enforces `<= 2` active skills.
    pub fn activate_skill(
        &self,
        current_active: &[String],
        skill_id: &str,
        availability: &HashMap<String, bool>,
    ) -> Result<(Vec<String>, Vec<String>), RouterError> {
        if !self.skills.iter().any(|s| s.manifest.id == skill_id) {
            return Err(RouterError::UnknownSkill(skill_id.to_string()));
        }
        if !availability.get(skill_id).copied().unwrap_or(true) {
            return Err(RouterError::SkillUnavailable(skill_id.to_string()));
        }

        let mut next: Vec<String> = current_active.to_vec();
        if !next.iter().any(|id| id == skill_id) {
            if next.len() >= MAX_ACTIVE_SKILLS {
                next.remove(0);
            }
            next.push(skill_id.to_string());
        }
        let tools = self.prune_tools_for_skills(&next);
        Ok((next, tools))
    }

    /// Prune tool list to `CORE_TOOLS` + exclusive tools of active skills, hard-capped at `<= 6` tools.
    pub fn prune_tools_for_skills(&self, active_skills: &[String]) -> Vec<String> {
        let mut tools: Vec<String> = CORE_TOOLS.iter().map(|s| (*s).to_string()).collect();

        for skill_id in active_skills.iter().take(MAX_ACTIVE_SKILLS) {
            if let Some(indexed) = self.skills.iter().find(|s| &s.manifest.id == skill_id) {
                for tool in &indexed.manifest.exclusive_tools {
                    if tools.len() >= MAX_TOOLS_PER_TURN {
                        break;
                    }
                    if !tools.contains(tool) {
                        tools.push(tool.clone());
                    }
                }
            }
            if tools.len() >= MAX_TOOLS_PER_TURN {
                break;
            }
        }

        tools.truncate(MAX_TOOLS_PER_TURN);
        tools
    }

    fn bm25_score(&self, doc: &IndexedSkill, query_tokens: &[String]) -> f64 {
        const K1: f64 = 1.2;
        const B: f64 = 0.75;

        let mut score = 0.0;
        let dl = doc.doc_len as f64;
        let mut seen = HashSet::new();

        for q in query_tokens {
            if !seen.insert(q) {
                continue;
            }
            let Some(&tf) = doc.term_freqs.get(q) else {
                continue;
            };
            let idf = self.idf.get(q).copied().unwrap_or(0.0);
            let tf_f = tf as f64;
            let denom = tf_f + K1 * (1.0 - B + B * (dl / self.avg_doc_len));
            score += idf * ((tf_f * (K1 + 1.0)) / denom);
        }

        score
    }
}

/// Lightweight deterministic signal extractor for common prompt cues.
pub fn detect_prompt_signals(prompt: &str, has_image_attachment: bool) -> Vec<String> {
    let mut signals = Vec::new();
    let lower = prompt.to_ascii_lowercase();

    if has_image_attachment {
        signals.push("has_image_attachment".to_string());
    }
    if lower.contains("http://") || lower.contains("https://") || lower.contains("localhost:") {
        signals.push("has_url_in_prompt".to_string());
    }
    if lower.contains("panicked at")
        || lower.contains("stack backtrace")
        || lower.contains("error[e")
        || lower.contains("traceback")
    {
        signals.push("has_error_trace".to_string());
    }
    if lower.contains(".csv")
        || lower.contains(".parquet")
        || lower.contains(".sqlite")
        || lower.contains(".ndjson")
    {
        signals.push("has_data_file".to_string());
    }

    signals
}

fn tokenize(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .filter(|s| s.len() >= 2)
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::load_skills_from_dir;
    use std::path::PathBuf;

    fn load_router() -> SkillRouter {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("skills");
        let manifests = load_skills_from_dir(&dir).unwrap();
        SkillRouter::new(manifests)
    }

    #[test]
    fn routes_web_url_prompt_under_2ms_and_caps_tools() {
        let router = load_router();
        let avail = HashMap::new();
        let prompt = "Tolong cek security header https://example.com/api";
        let signals = detect_prompt_signals(prompt, false);

        let decision = router.route(prompt, &signals, &avail);
        assert!(decision.latency_us < 2000, "Latency {}us >= 2ms", decision.latency_us);
        assert!(decision.active_skills.contains(&"web-client".to_string()));
        assert!(decision.active_skills.len() <= MAX_ACTIVE_SKILLS);
        assert!(decision.allowed_tools.len() <= MAX_TOOLS_PER_TURN);
    }

    #[test]
    fn casual_greeting_activates_zero_skills() {
        let router = load_router();
        let avail = HashMap::new();
        let decision = router.route("Halo pagi!", &[], &avail);
        assert!(decision.active_skills.is_empty());
        assert_eq!(decision.allowed_tools.len(), CORE_TOOLS.len());
    }

    #[test]
    fn skips_unavailable_skill_and_respects_escape_hatch_cap() {
        let router = load_router();
        let mut avail = HashMap::new();
        avail.insert("sec-audit".to_string(), false);

        let decision = router.route("Tolong audit security owasp cwe semgrep", &[], &avail);
        assert!(!decision.active_skills.contains(&"sec-audit".to_string()));

        // Escape hatch cap <= 2
        let (active, tools) = router
            .activate_skill(
                &["web-client".to_string(), "git-ops".to_string()],
                "systematic-debug",
                &avail,
            )
            .unwrap();
        assert_eq!(active, vec!["git-ops".to_string(), "systematic-debug".to_string()]);
        assert!(tools.len() <= MAX_TOOLS_PER_TURN);
    }

    #[test]
    fn compact_catalog_get_upsert_and_route_from_thinking() {
        let mut router = load_router();
        let catalog = router.compact_catalog_index();
        assert!(catalog.contains("playwright-browser("));
        assert!(catalog.contains("anti-slop-craft("));
        assert!(router.get_skill("GITHUB-OPS").is_some());

        let extra = router.route_from_thinking(
            "I should inspect the workflow logs with github-ops and run ruff.",
            &["git-ops".to_string()],
            2,
        );
        assert!(extra.iter().any(|s| s.id == "github-ops"));
        assert!(!extra.iter().any(|s| s.id == "git-ops"));
        assert!(extra.len() <= 2);

        let custom = crate::manifest::parse_skill_md(
            "---\nid: my-hot-skill\nversion: \"1.0\"\nrequires_cli: []\ntier1_builtin: true\n---\n\n## WHEN\nHot added\n\n## COMMANDS\nRun\n\n## ANTI-PATTERNS\nNone\n\n## OUTPUT CONTRACT\nDone\n",
        )
        .unwrap();
        router.upsert_skill(custom);
        assert!(router.get_skill("my-hot-skill").is_some());
    }
}
