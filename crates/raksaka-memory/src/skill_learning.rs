use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::db::{now_unix_secs, MemoryStore, Result};
use crate::episodic::distill_to_token_budget;

pub const MAX_CORRECTION_TOKENS: usize = 30;
pub const DEFAULT_DOCS_TTL_SECS: i64 = 24 * 60 * 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillStats {
    pub skill_id: String,
    pub enabled: bool,
    pub cli_available: bool,
    pub total_invocations: i64,
    pub success_count: i64,
    pub failure_count: i64,
    pub audit_match_count: i64,
    pub last_used_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillCorrection {
    pub id: i64,
    pub skill_id: String,
    pub error_pattern: String,
    pub fix_instruction: String,
    pub hit_count: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocsCacheEntry {
    pub query_key: String,
    pub content_summary: String,
    pub expires_at: i64,
}

impl MemoryStore {
    /// Ensures a `skill_stats` row exists for `skill_id`.
    pub fn ensure_skill_exists(&self, skill_id: &str) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR IGNORE INTO skill_stats (skill_id) VALUES (?1)",
            rusqlite::params![skill_id],
        )?;
        Ok(())
    }

    /// Updates `enabled` flag for a skill.
    pub fn set_skill_enabled(&self, skill_id: &str, enabled: bool) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO skill_stats (skill_id, enabled) VALUES (?1, ?2)
            ON CONFLICT(skill_id) DO UPDATE SET enabled = excluded.enabled
            ",
            rusqlite::params![skill_id, if enabled { 1 } else { 0 }],
        )?;
        Ok(())
    }

    /// Updates `cli_available` flag for a skill.
    pub fn set_cli_available(&self, skill_id: &str, available: bool) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO skill_stats (skill_id, cli_available) VALUES (?1, ?2)
            ON CONFLICT(skill_id) DO UPDATE SET cli_available = excluded.cli_available
            ",
            rusqlite::params![skill_id, if available { 1 } else { 0 }],
        )?;
        Ok(())
    }

    /// Records a skill invocation outcome and whether the `SKILL YANG DIPAKAI:` audit matched.
    pub fn record_skill_invocation(
        &self,
        skill_id: &str,
        success: bool,
        audit_matched: bool,
    ) -> Result<()> {
        let now = now_unix_secs();
        let succ_inc: i64 = if success { 1 } else { 0 };
        let fail_inc: i64 = if success { 0 } else { 1 };
        let audit_inc: i64 = if audit_matched { 1 } else { 0 };

        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO skill_stats (
                skill_id, total_invocations, success_count, failure_count, audit_match_count, last_used_at
            )
            VALUES (?1, 1, ?2, ?3, ?4, ?5)
            ON CONFLICT(skill_id) DO UPDATE SET
                total_invocations = skill_stats.total_invocations + 1,
                success_count = skill_stats.success_count + ?2,
                failure_count = skill_stats.failure_count + ?3,
                audit_match_count = skill_stats.audit_match_count + ?4,
                last_used_at = ?5
            ",
            rusqlite::params![skill_id, succ_inc, fail_inc, audit_inc, now],
        )?;
        Ok(())
    }

    /// Fetches `skill_stats` for one skill.
    pub fn get_skill_stats(&self, skill_id: &str) -> Result<Option<SkillStats>> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "
                SELECT skill_id, enabled, cli_available, total_invocations,
                       success_count, failure_count, audit_match_count, last_used_at
                FROM skill_stats
                WHERE skill_id = ?1
                ",
                rusqlite::params![skill_id],
                |r| {
                    Ok(SkillStats {
                        skill_id: r.get(0)?,
                        enabled: r.get::<_, i64>(1)? != 0,
                        cli_available: r.get::<_, i64>(2)? != 0,
                        total_invocations: r.get(3)?,
                        success_count: r.get(4)?,
                        failure_count: r.get(5)?,
                        audit_match_count: r.get(6)?,
                        last_used_at: r.get(7)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    /// Lists all `skill_stats` ordered by `skill_id`.
    pub fn list_skill_stats(&self) -> Result<Vec<SkillStats>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "
            SELECT skill_id, enabled, cli_available, total_invocations,
                   success_count, failure_count, audit_match_count, last_used_at
            FROM skill_stats
            ORDER BY skill_id ASC
            ",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(SkillStats {
                skill_id: r.get(0)?,
                enabled: r.get::<_, i64>(1)? != 0,
                cli_available: r.get::<_, i64>(2)? != 0,
                total_invocations: r.get(3)?,
                success_count: r.get(4)?,
                failure_count: r.get(5)?,
                audit_match_count: r.get(6)?,
                last_used_at: r.get(7)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    /// Stores or updates a 1-line self-healing command correction (`<= 30` tokens) bound to `skill_id`.
    pub fn record_skill_correction(
        &self,
        skill_id: &str,
        error_pattern: &str,
        fix_instruction: &str,
    ) -> Result<i64> {
        self.ensure_skill_exists(skill_id)?;
        let single_line = fix_instruction
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let bounded_fix = distill_to_token_budget(&single_line, MAX_CORRECTION_TOKENS);
        let now = now_unix_secs();

        let conn = self.lock_conn()?;
        let existing_id: Option<i64> = conn
            .query_row(
                "SELECT id FROM skill_corrections WHERE skill_id = ?1 AND error_pattern = ?2",
                rusqlite::params![skill_id, error_pattern],
                |r| r.get(0),
            )
            .optional()?;

        if let Some(id) = existing_id {
            conn.execute(
                "UPDATE skill_corrections SET fix_instruction = ?2, hit_count = hit_count + 1 WHERE id = ?1",
                rusqlite::params![id, bounded_fix],
            )?;
            Ok(id)
        } else {
            conn.execute(
                "
                INSERT INTO skill_corrections (skill_id, error_pattern, fix_instruction, hit_count, created_at)
                VALUES (?1, ?2, ?3, 1, ?4)
                ",
                rusqlite::params![skill_id, error_pattern, bounded_fix, now],
            )?;
            Ok(conn.last_insert_rowid())
        }
    }

    /// Retrieves all learned corrections bound to `skill_id`, ordered by `hit_count DESC`.
    pub fn get_skill_corrections(&self, skill_id: &str) -> Result<Vec<SkillCorrection>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "
            SELECT id, skill_id, error_pattern, fix_instruction, hit_count, created_at
            FROM skill_corrections
            WHERE skill_id = ?1
            ORDER BY hit_count DESC, id DESC
            ",
        )?;
        let rows = stmt.query_map(rusqlite::params![skill_id], |r| {
            Ok(SkillCorrection {
                id: r.get(0)?,
                skill_id: r.get(1)?,
                error_pattern: r.get(2)?,
                fix_instruction: r.get(3)?,
                hit_count: r.get(4)?,
                created_at: r.get(5)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    /// Stores a documentation summary in `docs_cache` with a 24h TTL (or custom TTL).
    pub fn put_docs_cache(
        &self,
        query_key: &str,
        content_summary: &str,
        ttl_secs: Option<i64>,
    ) -> Result<()> {
        let now = now_unix_secs();
        let expires_at = now + ttl_secs.unwrap_or(DEFAULT_DOCS_TTL_SECS);
        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO docs_cache (query_key, content_summary, expires_at)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(query_key) DO UPDATE SET
                content_summary = excluded.content_summary,
                expires_at = excluded.expires_at
            ",
            rusqlite::params![query_key, content_summary, expires_at],
        )?;
        Ok(())
    }

    /// Reads a `docs_cache` entry if it has not expired at `now_unix_secs()`.
    pub fn get_docs_cache(&self, query_key: &str) -> Result<Option<DocsCacheEntry>> {
        self.get_docs_cache_at(query_key, now_unix_secs())
    }

    /// Deterministic timestamp variant of `get_docs_cache` for testing TTL expiry.
    pub fn get_docs_cache_at(
        &self,
        query_key: &str,
        now_secs: i64,
    ) -> Result<Option<DocsCacheEntry>> {
        let conn = self.lock_conn()?;
        let entry = conn
            .query_row(
                "SELECT query_key, content_summary, expires_at FROM docs_cache WHERE query_key = ?1",
                rusqlite::params![query_key],
                |r| {
                    Ok(DocsCacheEntry {
                        query_key: r.get(0)?,
                        content_summary: r.get(1)?,
                        expires_at: r.get(2)?,
                    })
                },
            )
            .optional()?;

        match entry {
            Some(e) if e.expires_at > now_secs => Ok(Some(e)),
            Some(_) => {
                conn.execute(
                    "DELETE FROM docs_cache WHERE query_key = ?1",
                    rusqlite::params![query_key],
                )?;
                Ok(None)
            }
            None => Ok(None),
        }
    }
}
