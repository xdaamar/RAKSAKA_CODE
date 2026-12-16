use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::db::{now_unix_secs, MemoryStore, Result};

/// Record of a tool execution already completed in the current turn,
/// used by the Idempotency Guard on Seamless Resume (FR-07.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutedToolRecord {
    pub hash: String,
    pub name: String,
    pub summary: String,
}

/// Pending tool call that had not yet executed when Pause/Break occurred.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingToolCall {
    pub call_id: String,
    pub name: String,
    pub args_json: String,
}

/// Full checkpoint snapshot for Pause / Break -> Unload -> Seamless Resume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionCheckpoint {
    pub session_id: String,
    pub lifecycle_state: String,
    pub partial_thinking: String,
    pub partial_response: String,
    pub active_skills: Vec<String>,
    pub pending_tools: Vec<PendingToolCall>,
    pub executed_tools: Vec<ExecutedToolRecord>,
    pub model_was_unloaded: bool,
    pub pause_reason: String,
    pub created_at: i64,
}

impl SessionCheckpoint {
    /// Returns true if a tool with `hash` has already been executed in this checkpoint.
    pub fn is_tool_executed(&self, hash: &str) -> bool {
        self.executed_tools.iter().any(|t| t.hash == hash)
    }
}

impl MemoryStore {
    /// Saves or replaces the checkpoint for `session_id`.
    pub fn save_checkpoint(&self, cp: &SessionCheckpoint) -> Result<()> {
        let active_skills_json = serde_json::to_string(&cp.active_skills)?;
        let pending_tools_json = serde_json::to_string(&cp.pending_tools)?;
        let executed_tools_json = serde_json::to_string(&cp.executed_tools)?;
        let unloaded: i64 = if cp.model_was_unloaded { 1 } else { 0 };
        let created_at = if cp.created_at > 0 {
            cp.created_at
        } else {
            now_unix_secs()
        };

        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO session_checkpoints (
                session_id, lifecycle_state, partial_thinking, partial_response,
                active_skills_json, pending_tools_json, executed_tools_json,
                model_was_unloaded, pause_reason, created_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(session_id) DO UPDATE SET
                lifecycle_state = excluded.lifecycle_state,
                partial_thinking = excluded.partial_thinking,
                partial_response = excluded.partial_response,
                active_skills_json = excluded.active_skills_json,
                pending_tools_json = excluded.pending_tools_json,
                executed_tools_json = excluded.executed_tools_json,
                model_was_unloaded = excluded.model_was_unloaded,
                pause_reason = excluded.pause_reason,
                created_at = excluded.created_at
            ",
            rusqlite::params![
                cp.session_id,
                cp.lifecycle_state,
                cp.partial_thinking,
                cp.partial_response,
                active_skills_json,
                pending_tools_json,
                executed_tools_json,
                unloaded,
                cp.pause_reason,
                created_at
            ],
        )?;
        Ok(())
    }

    /// Loads the saved checkpoint for `session_id`, if any.
    pub fn load_checkpoint(&self, session_id: &str) -> Result<Option<SessionCheckpoint>> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "
                SELECT session_id, lifecycle_state, partial_thinking, partial_response,
                       active_skills_json, pending_tools_json, executed_tools_json,
                       model_was_unloaded, pause_reason, created_at
                FROM session_checkpoints
                WHERE session_id = ?1
                ",
                rusqlite::params![session_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, i64>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, i64>(9)?,
                    ))
                },
            )
            .optional()?;

        match row {
            Some((
                session_id,
                lifecycle_state,
                partial_thinking,
                partial_response,
                active_skills_json,
                pending_tools_json,
                executed_tools_json,
                model_was_unloaded,
                pause_reason,
                created_at,
            )) => {
                let active_skills: Vec<String> = serde_json::from_str(&active_skills_json)?;
                let pending_tools: Vec<PendingToolCall> = serde_json::from_str(&pending_tools_json)?;
                let executed_tools: Vec<ExecutedToolRecord> =
                    serde_json::from_str(&executed_tools_json)?;

                Ok(Some(SessionCheckpoint {
                    session_id,
                    lifecycle_state,
                    partial_thinking,
                    partial_response,
                    active_skills,
                    pending_tools,
                    executed_tools,
                    model_was_unloaded: model_was_unloaded != 0,
                    pause_reason,
                    created_at,
                }))
            }
            None => Ok(None),
        }
    }

    /// Deletes a checkpoint once resumed or discarded.
    pub fn delete_checkpoint(&self, session_id: &str) -> Result<bool> {
        let conn = self.lock_conn()?;
        let affected = conn.execute(
            "DELETE FROM session_checkpoints WHERE session_id = ?1",
            rusqlite::params![session_id],
        )?;
        Ok(affected > 0)
    }

    /// Marks `model_was_unloaded = 1` on an existing checkpoint.
    pub fn mark_checkpoint_model_unloaded(&self, session_id: &str, unloaded: bool) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE session_checkpoints SET model_was_unloaded = ?2 WHERE session_id = ?1",
            rusqlite::params![session_id, if unloaded { 1 } else { 0 }],
        )?;
        Ok(())
    }
}
