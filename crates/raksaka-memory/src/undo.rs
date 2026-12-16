use std::path::Path;

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::db::{now_unix_secs, MemoryStore, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileUndoSnapshot {
    pub id: i64,
    pub session_id: String,
    pub turn_id: i64,
    pub file_path: String,
    pub existed_before: bool,
    pub previous_content: Option<Vec<u8>>,
    pub created_at: i64,
}

impl MemoryStore {
    /// Saves a pre-edit snapshot for `(session_id, turn_id)` so Undo Last Turn can restore it.
    pub fn save_undo_snapshot(
        &self,
        session_id: &str,
        turn_id: i64,
        file_path: &str,
        existed_before: bool,
        previous_content: Option<&[u8]>,
    ) -> Result<i64> {
        let now = now_unix_secs();
        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO file_undo_snapshots (
                session_id, turn_id, file_path, existed_before, previous_content, created_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ",
            rusqlite::params![
                session_id,
                turn_id,
                file_path,
                if existed_before { 1 } else { 0 },
                previous_content,
                now
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Returns all snapshots for `(session_id, turn_id)` in reverse creation order
    /// (so multiple edits to the same file in one turn restore cleanly).
    pub fn get_turn_snapshots(
        &self,
        session_id: &str,
        turn_id: i64,
    ) -> Result<Vec<FileUndoSnapshot>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "
            SELECT id, session_id, turn_id, file_path, existed_before, previous_content, created_at
            FROM file_undo_snapshots
            WHERE session_id = ?1 AND turn_id = ?2
            ORDER BY id DESC
            ",
        )?;
        let rows = stmt.query_map(rusqlite::params![session_id, turn_id], |r| {
            Ok(FileUndoSnapshot {
                id: r.get(0)?,
                session_id: r.get(1)?,
                turn_id: r.get(2)?,
                file_path: r.get(3)?,
                existed_before: r.get::<_, i64>(4)? != 0,
                previous_content: r.get(5)?,
                created_at: r.get(6)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    /// Returns the most recent `turn_id` that has undo snapshots for `session_id`.
    pub fn get_latest_undo_turn_id(&self, session_id: &str) -> Result<Option<i64>> {
        let conn = self.lock_conn()?;
        let turn_id = conn
            .query_row(
                "SELECT MAX(turn_id) FROM file_undo_snapshots WHERE session_id = ?1",
                rusqlite::params![session_id],
                |r| r.get::<_, Option<i64>>(0),
            )
            .optional()?
            .flatten();
        Ok(turn_id)
    }

    /// Restores all files modified in `(session_id, turn_id)` atomically on disk
    /// and removes the consumed snapshots from SQLite. Returns the list of restored file paths.
    pub fn restore_turn(&self, session_id: &str, turn_id: i64) -> Result<Vec<String>> {
        let snapshots = self.get_turn_snapshots(session_id, turn_id)?;
        if snapshots.is_empty() {
            return Ok(Vec::new());
        }

        let mut restored_paths = Vec::with_capacity(snapshots.len());
        for snap in &snapshots {
            let target = Path::new(&snap.file_path);
            if snap.existed_before {
                if let Some(parent) = target.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)?;
                    }
                }
                let bytes = snap.previous_content.as_deref().unwrap_or(&[]);
                let tmp_path = target.with_extension("raksaka.undo.tmp");
                std::fs::write(&tmp_path, bytes)?;
                std::fs::rename(&tmp_path, target)?;
            } else if target.exists() {
                std::fs::remove_file(target)?;
            }
            restored_paths.push(snap.file_path.clone());
        }

        let conn = self.lock_conn()?;
        conn.execute(
            "DELETE FROM file_undo_snapshots WHERE session_id = ?1 AND turn_id = ?2",
            rusqlite::params![session_id, turn_id],
        )?;

        Ok(restored_paths)
    }
}
