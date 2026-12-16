use serde::{Deserialize, Serialize};

use crate::db::{now_unix_secs, MemoryStore, Result};

pub const MAX_LESSON_TOKENS: usize = 40;
pub const MAX_RECALL_LESSONS: usize = 3;
pub const MAX_RECALL_TOTAL_TOKENS: usize = 250;
pub const CHECKPOINT_RETENTION_SECS: i64 = 14 * 24 * 60 * 60;
pub const MAX_UNDO_TURNS_PER_SESSION: i64 = 30;
pub const MAX_SYSTEM_LOGS_ROWS: i64 = 5000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodicLesson {
    pub id: i64,
    pub workspace_hash: String,
    pub category: String,
    pub trigger_keywords: String,
    pub lesson_text: String,
    pub hit_count: i64,
    pub created_at: i64,
    pub last_used_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PruneReport {
    pub checkpoints_pruned: usize,
    pub undo_snapshots_pruned: usize,
    pub system_logs_pruned: usize,
}

/// Fast deterministic token count estimator (~1.33 tokens per whitespace-delimited word,
/// or char_len/4, whichever is larger for non-empty strings).
pub fn estimate_tokens(text: &str) -> usize {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    let words = trimmed.split_whitespace().count();
    let word_est = (words * 4).div_ceil(3);
    let char_est = trimmed.len().div_ceil(4);
    word_est.max(char_est).max(1)
}

/// Distills text down to at most `max_tokens` tokens cleanly on word boundaries.
pub fn distill_to_token_budget(text: &str, max_tokens: usize) -> String {
    let cleaned = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if estimate_tokens(&cleaned) <= max_tokens {
        return cleaned;
    }
    let mut out = String::new();
    for word in cleaned.split_whitespace() {
        let candidate = if out.is_empty() {
            word.to_string()
        } else {
            format!("{out} {word}")
        };
        if estimate_tokens(&candidate) > max_tokens {
            break;
        }
        out = candidate;
    }
    out
}

/// Sanitizes an arbitrary user/task query into a safe FTS5 OR query.
fn build_safe_fts5_query(query: &str) -> Option<String> {
    let terms: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|s| s.len() >= 2)
        .map(|s| format!("\"{}\"", s.to_lowercase()))
        .take(12)
        .collect();

    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" OR "))
    }
}

impl MemoryStore {
    /// Distills `lesson_text` to `<= 40` tokens and inserts it into `episodic_lessons`
    /// (FTS5 index is automatically updated via SQLite triggers).
    pub fn distill_and_insert_lesson(
        &self,
        workspace_hash: &str,
        category: &str,
        trigger_keywords: &str,
        lesson_text: &str,
    ) -> Result<i64> {
        let distilled = distill_to_token_budget(lesson_text, MAX_LESSON_TOKENS);
        let now = now_unix_secs();
        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO episodic_lessons (
                workspace_hash, category, trigger_keywords, lesson_text, hit_count, created_at, last_used_at
            )
            VALUES (?1, ?2, ?3, ?4, 1, ?5, ?5)
            ",
            rusqlite::params![workspace_hash, category, trigger_keywords, distilled, now],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Recalls up to Top-3 most relevant lessons using FTS5 BM25 ranking,
    /// capped at `<= 250` total tokens across returned lessons.
    /// Matches lessons scoped to `workspace_hash` or global (`'*'`).
    pub fn recall_top_lessons(
        &self,
        workspace_hash: &str,
        query: &str,
    ) -> Result<Vec<EpisodicLesson>> {
        let Some(fts_query) = build_safe_fts5_query(query) else {
            return Ok(Vec::new());
        };

        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "
            SELECT e.id, e.workspace_hash, e.category, e.trigger_keywords,
                   e.lesson_text, e.hit_count, e.created_at, e.last_used_at
            FROM lessons_fts f
            JOIN episodic_lessons e ON e.id = f.rowid
            WHERE lessons_fts MATCH ?1
              AND (e.workspace_hash = ?2 OR e.workspace_hash = '*')
            ORDER BY bm25(lessons_fts) ASC, e.hit_count DESC, e.last_used_at DESC
            LIMIT 10
            ",
        )?;

        let rows = stmt.query_map(rusqlite::params![fts_query, workspace_hash], |r| {
            Ok(EpisodicLesson {
                id: r.get(0)?,
                workspace_hash: r.get(1)?,
                category: r.get(2)?,
                trigger_keywords: r.get(3)?,
                lesson_text: r.get(4)?,
                hit_count: r.get(5)?,
                created_at: r.get(6)?,
                last_used_at: r.get(7)?,
            })
        })?;

        let mut selected = Vec::new();
        let mut total_tokens = 0usize;

        for row in rows {
            let lesson = row?;
            let tok = estimate_tokens(&lesson.lesson_text);
            if selected.len() >= MAX_RECALL_LESSONS {
                break;
            }
            if total_tokens + tok > MAX_RECALL_TOTAL_TOKENS {
                continue;
            }
            total_tokens += tok;
            selected.push(lesson);
        }

        drop(stmt);

        if !selected.is_empty() {
            let now = now_unix_secs();
            for l in &mut selected {
                conn.execute(
                    "UPDATE episodic_lessons SET hit_count = hit_count + 1, last_used_at = ?2 WHERE id = ?1",
                    rusqlite::params![l.id, now],
                )?;
                l.hit_count += 1;
                l.last_used_at = now;
            }
        }

        Ok(selected)
    }

    /// Prunes stale checkpoints (> 14 days), old undo snapshots (> 30 turns per session),
    /// excess system_logs (> 5000 rows), and runs `PRAGMA incremental_vacuum(200)` (NFR-06).
    pub fn prune_and_vacuum(&self) -> Result<PruneReport> {
        self.prune_and_vacuum_at(now_unix_secs())
    }

    /// Deterministic timestamp variant of `prune_and_vacuum` for testing.
    pub fn prune_and_vacuum_at(&self, now_secs: i64) -> Result<PruneReport> {
        let mut report = PruneReport::default();
        {
            let conn = self.lock_conn()?;
            let cutoff_cp = now_secs - CHECKPOINT_RETENTION_SECS;
            report.checkpoints_pruned = conn.execute(
                "DELETE FROM session_checkpoints WHERE created_at < ?1",
                rusqlite::params![cutoff_cp],
            )?;

            // Keep only the latest 30 distinct turn_id values per session_id
            report.undo_snapshots_pruned = conn.execute(
                "
                DELETE FROM file_undo_snapshots
                WHERE id IN (
                    SELECT u.id
                    FROM file_undo_snapshots u
                    WHERE (
                        SELECT COUNT(DISTINCT u2.turn_id)
                        FROM file_undo_snapshots u2
                        WHERE u2.session_id = u.session_id AND u2.turn_id > u.turn_id
                    ) >= ?1
                )
                ",
                rusqlite::params![MAX_UNDO_TURNS_PER_SESSION],
            )?;

            // Keep only the newest 5000 rows in system_logs
            report.system_logs_pruned = conn.execute(
                "
                DELETE FROM system_logs
                WHERE id NOT IN (
                    SELECT id FROM system_logs ORDER BY id DESC LIMIT ?1
                )
                ",
                rusqlite::params![MAX_SYSTEM_LOGS_ROWS],
            )?;

            conn.execute_batch("PRAGMA incremental_vacuum(200);")?;
        }
        Ok(report)
    }
}
