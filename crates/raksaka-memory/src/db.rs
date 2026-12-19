use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MemoryError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Database lock poisoned")]
    LockPoisoned,
    #[error("Missing LOCALAPPDATA environment variable")]
    MissingAppData,
}

pub type Result<T> = std::result::Result<T, MemoryError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalibratedModelRecord {
    pub base_model: String,
    pub provider: String,
    pub calibrated_model_name: String,
    pub rules_sha256: String,
    pub user_name: String,
    pub smoke_test_passed: bool,
    pub calibrated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    pub id: String,
    pub title: String,
    pub workspace_path: String,
    pub message_count: usize,
    pub size_bytes: u64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredMessage {
    pub id: i64,
    pub role: String,
    pub raw_content: String,
    pub thinking_content: String,
    pub thinking_duration_ms: u64,
    pub thinking_tokens: u32,
    pub reported_skills: String,
    pub actual_skills: String,
    pub audit_status: String,
    pub created_at: i64,
}

/// Returns `%LOCALAPPDATA%\RaksakaCode\sessions`, creating it if it does not exist.
pub fn sessions_root_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("RaksakaCode").join("sessions");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn dir_size_bytes(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total = total.saturating_add(dir_size_bytes(&p));
            } else if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

fn short_workspace_hash(workspace_path: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in workspace_path.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.trim().chars().take(max_chars).collect()
}
pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Thread-safe embedded SQLite + FTS5 store for Raksaka Code.
#[derive(Clone)]
pub struct MemoryStore {
    conn: Arc<Mutex<Connection>>,
    sessions_dir: Option<PathBuf>,
}

impl MemoryStore {
    /// Opens (or creates) the production database at `%LOCALAPPDATA%\RaksakaCode\raksaka.db`.
    pub fn open_default() -> Result<Self> {
        let local_app_data =
            std::env::var_os("LOCALAPPDATA").ok_or(MemoryError::MissingAppData)?;
        let db_path = PathBuf::from(local_app_data)
            .join("RaksakaCode")
            .join("raksaka.db");
        let mut store = Self::open_at_path(&db_path)?;
        store.sessions_dir = Some(sessions_root_dir());
        Ok(store)
    }

    /// Opens (or creates) a SQLite database at the given file path.
    pub fn open_at_path(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        let sessions_dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.join("sessions"));
        Self::init_connection(conn, sessions_dir)
    }

    /// Opens an in-memory SQLite database for unit and integration tests.
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init_connection(conn, None)
    }

    /// Overrides the per-session disk attachment directory (useful for isolated tests).
    pub fn with_sessions_dir(mut self, dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        self.sessions_dir = Some(dir);
        self
    }

    fn init_connection(conn: Connection, sessions_dir: Option<PathBuf>) -> Result<Self> {
        // Apply mandatory RAM & SSD optimization PRAGMAs before schema creation
        // so auto_vacuum=INCREMENTAL takes effect on fresh databases.
        conn.execute_batch(
            "
            PRAGMA auto_vacuum = INCREMENTAL;
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA cache_size = -2000;
            PRAGMA temp_store = FILE;
            PRAGMA foreign_keys = ON;
            ",
        )?;

        Self::run_migrations(&conn)?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            sessions_dir,
        })
    }

    fn run_migrations(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "
            -- 1. Sesi Percakapan & Workspace
            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                workspace_path TEXT NOT NULL,
                workspace_hash TEXT NOT NULL,
                model_name TEXT NOT NULL,
                title TEXT NOT NULL,
                compacted_summary TEXT DEFAULT '',
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            -- 2. Riwayat Pesan (Mendukung Virtualized Chat GUI max 40 bubble di RAM)
            CREATE TABLE IF NOT EXISTS messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                role TEXT NOT NULL,
                raw_content TEXT NOT NULL,
                thinking_content TEXT DEFAULT '',
                thinking_duration_ms INTEGER DEFAULT 0,
                thinking_tokens INTEGER DEFAULT 0,
                reported_skills TEXT DEFAULT '',
                actual_skills TEXT DEFAULT '',
                audit_status TEXT DEFAULT 'none',
                image_path_ref TEXT DEFAULT NULL,
                token_estimate INTEGER DEFAULT 0,
                created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id, id DESC);

            -- 3. Checkpoint untuk Pause / Break -> Unload -> Seamless Resume
            CREATE TABLE IF NOT EXISTS session_checkpoints (
                session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
                lifecycle_state TEXT NOT NULL,
                partial_thinking TEXT DEFAULT '',
                partial_response TEXT DEFAULT '',
                active_skills_json TEXT NOT NULL,
                pending_tools_json TEXT DEFAULT '[]',
                executed_tools_json TEXT DEFAULT '[]',
                model_was_unloaded INTEGER DEFAULT 0,
                pause_reason TEXT DEFAULT 'user_click',
                created_at INTEGER NOT NULL
            );

            -- 4. Snapshot Atomic Undo Last Turn
            CREATE TABLE IF NOT EXISTS file_undo_snapshots (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                turn_id INTEGER NOT NULL,
                file_path TEXT NOT NULL,
                existed_before INTEGER NOT NULL,
                previous_content BLOB,
                created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_undo_turn ON file_undo_snapshots(session_id, turn_id DESC);

            -- 5. Episodic Memory + FTS5 Search
            CREATE TABLE IF NOT EXISTS episodic_lessons (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                workspace_hash TEXT NOT NULL,
                category TEXT NOT NULL,
                trigger_keywords TEXT NOT NULL,
                lesson_text TEXT NOT NULL,
                hit_count INTEGER DEFAULT 1,
                created_at INTEGER NOT NULL,
                last_used_at INTEGER NOT NULL
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS lessons_fts USING fts5(
                trigger_keywords,
                lesson_text,
                content='episodic_lessons',
                content_rowid='id',
                tokenize='porter unicode61'
            );

            -- Sinkronisasi Trigger FTS5
            CREATE TRIGGER IF NOT EXISTS lessons_ai AFTER INSERT ON episodic_lessons BEGIN
                INSERT INTO lessons_fts(rowid, trigger_keywords, lesson_text)
                VALUES (new.id, new.trigger_keywords, new.lesson_text);
            END;
            CREATE TRIGGER IF NOT EXISTS lessons_ad AFTER DELETE ON episodic_lessons BEGIN
                INSERT INTO lessons_fts(lessons_fts, rowid, trigger_keywords, lesson_text)
                VALUES ('delete', old.id, old.trigger_keywords, old.lesson_text);
            END;
            CREATE TRIGGER IF NOT EXISTS lessons_au AFTER UPDATE ON episodic_lessons BEGIN
                INSERT INTO lessons_fts(lessons_fts, rowid, trigger_keywords, lesson_text)
                VALUES ('delete', old.id, old.trigger_keywords, old.lesson_text);
                INSERT INTO lessons_fts(rowid, trigger_keywords, lesson_text)
                VALUES (new.id, new.trigger_keywords, new.lesson_text);
            END;

            -- 6. Skill Telemetry & Self-Healing Corrections
            CREATE TABLE IF NOT EXISTS skill_stats (
                skill_id TEXT PRIMARY KEY,
                enabled INTEGER DEFAULT 1,
                cli_available INTEGER DEFAULT 1,
                total_invocations INTEGER DEFAULT 0,
                success_count INTEGER DEFAULT 0,
                failure_count INTEGER DEFAULT 0,
                audit_match_count INTEGER DEFAULT 0,
                last_used_at INTEGER DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS skill_corrections (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                skill_id TEXT NOT NULL REFERENCES skill_stats(skill_id) ON DELETE CASCADE,
                error_pattern TEXT NOT NULL,
                fix_instruction TEXT NOT NULL,
                hit_count INTEGER DEFAULT 1,
                created_at INTEGER NOT NULL
            );

            -- 7. Cache Dokumentasi live-docs (TTL 24 jam)
            CREATE TABLE IF NOT EXISTS docs_cache (
                query_key TEXT PRIMARY KEY,
                content_summary TEXT NOT NULL,
                expires_at INTEGER NOT NULL
            );

            -- 8. Diagnostics & Audit Event Log
            CREATE TABLE IF NOT EXISTS system_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                level TEXT NOT NULL,
                tag TEXT NOT NULL,
                message TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );

            -- 9. App Settings & User Profile
            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            -- 10. Calibrated Models Registry
            CREATE TABLE IF NOT EXISTS calibrated_models (
                base_model TEXT NOT NULL,
                provider TEXT NOT NULL,
                calibrated_model_name TEXT NOT NULL,
                rules_sha256 TEXT NOT NULL,
                user_name TEXT NOT NULL,
                smoke_test_passed INTEGER NOT NULL,
                calibrated_at INTEGER NOT NULL,
                PRIMARY KEY (base_model, provider)
            );
            ",
        )?;
        Ok(())
    }

    pub(crate) fn lock_conn(&self) -> Result<MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| MemoryError::LockPoisoned)
    }

    /// Creates or updates a session record.
    pub fn upsert_session(
        &self,
        id: &str,
        workspace_path: &str,
        workspace_hash: &str,
        model_name: &str,
        title: &str,
    ) -> Result<()> {
        let now = now_unix_secs();
        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO sessions (id, workspace_path, workspace_hash, model_name, title, created_at, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
            ON CONFLICT(id) DO UPDATE SET
                workspace_path = excluded.workspace_path,
                workspace_hash = excluded.workspace_hash,
                model_name = excluded.model_name,
                title = excluded.title,
                updated_at = excluded.updated_at
            ",
            rusqlite::params![id, workspace_path, workspace_hash, model_name, title, now],
        )?;
        Ok(())
    }

    /// Appends a structured diagnostic log entry into `system_logs`.
    pub fn append_system_log(&self, level: &str, tag: &str, message: &str) -> Result<()> {
        let now = now_unix_secs();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO system_logs (level, tag, message, created_at) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![level, tag, message, now],
        )?;
        Ok(())
    }

    /// Runs `PRAGMA wal_checkpoint(TRUNCATE)` for clean shutdown (NFR-04).
    pub fn wal_checkpoint_truncate(&self) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }

    /// Runs `PRAGMA incremental_vacuum(pages)` to reclaim SSD space (NFR-06).
    pub fn incremental_vacuum(&self, pages: u32) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute_batch(&format!("PRAGMA incremental_vacuum({pages});"))?;
        Ok(())
    }

    /// Reads a setting from `app_settings` by key.
    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.lock_conn()?;
        let val = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                rusqlite::params![key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(val)
    }

    /// Inserts or updates a setting in `app_settings`.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let now = now_unix_secs();
        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO app_settings (key, value, updated_at)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(key) DO UPDATE SET
                value = excluded.value,
                updated_at = excluded.updated_at
            ",
            rusqlite::params![key, value, now],
        )?;
        Ok(())
    }

    /// Returns the persisted user display name, if set.
    pub fn get_user_name(&self) -> Result<Option<String>> {
        self.get_setting("user_name")
    }

    /// Persists the user display name.
    pub fn set_user_name(&self, name: &str) -> Result<()> {
        self.set_setting("user_name", name.trim())
    }

    /// Returns true if initial onboarding has been completed.
    pub fn is_onboarding_completed(&self) -> Result<bool> {
        Ok(matches!(
            self.get_setting("onboarding_completed")?.as_deref(),
            Some("true" | "1")
        ))
    }

    /// Marks initial onboarding as completed or incomplete.
    pub fn set_onboarding_completed(&self, done: bool) -> Result<()> {
        self.set_setting("onboarding_completed", if done { "true" } else { "false" })
    }

    /// Inserts or updates a calibrated model record in `calibrated_models`.
    pub fn upsert_calibrated_model(&self, rec: &CalibratedModelRecord) -> Result<()> {
        let calibrated_at = if rec.calibrated_at > 0 {
            rec.calibrated_at
        } else {
            now_unix_secs()
        };
        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO calibrated_models (
                base_model, provider, calibrated_model_name, rules_sha256,
                user_name, smoke_test_passed, calibrated_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(base_model, provider) DO UPDATE SET
                calibrated_model_name = excluded.calibrated_model_name,
                rules_sha256 = excluded.rules_sha256,
                user_name = excluded.user_name,
                smoke_test_passed = excluded.smoke_test_passed,
                calibrated_at = excluded.calibrated_at
            ",
            rusqlite::params![
                rec.base_model,
                rec.provider,
                rec.calibrated_model_name,
                rec.rules_sha256,
                rec.user_name,
                if rec.smoke_test_passed { 1 } else { 0 },
                calibrated_at
            ],
        )?;
        Ok(())
    }

    /// Fetches a calibrated model record by `(base_model, provider)`.
    pub fn get_calibrated_model(
        &self,
        base_model: &str,
        provider: &str,
    ) -> Result<Option<CalibratedModelRecord>> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "
                SELECT base_model, provider, calibrated_model_name, rules_sha256,
                       user_name, smoke_test_passed, calibrated_at
                FROM calibrated_models
                WHERE base_model = ?1 AND provider = ?2
                ",
                rusqlite::params![base_model, provider],
                |r| {
                    Ok(CalibratedModelRecord {
                        base_model: r.get(0)?,
                        provider: r.get(1)?,
                        calibrated_model_name: r.get(2)?,
                        rules_sha256: r.get(3)?,
                        user_name: r.get(4)?,
                        smoke_test_passed: r.get::<_, i64>(5)? != 0,
                        calibrated_at: r.get(6)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    /// Lists all calibrated model records ordered by `calibrated_at DESC`.
    pub fn list_calibrated_models(&self) -> Result<Vec<CalibratedModelRecord>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "
            SELECT base_model, provider, calibrated_model_name, rules_sha256,
                   user_name, smoke_test_passed, calibrated_at
            FROM calibrated_models
            ORDER BY calibrated_at DESC, base_model ASC
            ",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(CalibratedModelRecord {
                base_model: r.get(0)?,
                provider: r.get(1)?,
                calibrated_model_name: r.get(2)?,
                rules_sha256: r.get(3)?,
                user_name: r.get(4)?,
                smoke_test_passed: r.get::<_, i64>(5)? != 0,
                calibrated_at: r.get(6)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    /// Returns true only when the model is calibrated, passed smoke test, and matches
    /// both `current_rules_sha256` and `current_user_name`.
    pub fn is_model_calibrated(
        &self,
        base_model: &str,
        provider: &str,
        current_rules_sha256: &str,
        current_user_name: &str,
    ) -> Result<bool> {
        let Some(rec) = self.get_calibrated_model(base_model, provider)? else {
            return Ok(false);
        };
        Ok(rec.smoke_test_passed
            && rec.rules_sha256 == current_rules_sha256
            && rec.user_name == current_user_name)
    }

    /// Ensures a session exists and refreshes its `updated_at` timestamp.
    /// Truncates `title` safely by Unicode scalar count (`chars().take(60)`).
    pub fn ensure_session(
        &self,
        session_id: &str,
        workspace_path: &str,
        model_name: &str,
        title: &str,
    ) -> Result<()> {
        let now = now_unix_secs();
        let clean_title = {
            let t = truncate_chars(title, 60);
            if t.is_empty() {
                "New Session".to_string()
            } else {
                t
            }
        };
        let ws_hash = short_workspace_hash(workspace_path);
        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO sessions (id, workspace_path, workspace_hash, model_name, title, created_at, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
            ON CONFLICT(id) DO UPDATE SET
                workspace_path = excluded.workspace_path,
                workspace_hash = excluded.workspace_hash,
                model_name = excluded.model_name,
                title = CASE WHEN sessions.title = '' OR sessions.title = 'New Session' THEN excluded.title ELSE sessions.title END,
                updated_at = excluded.updated_at
            ",
            rusqlite::params![session_id, workspace_path, ws_hash, model_name, clean_title, now],
        )?;
        Ok(())
    }

    /// Inserts a chat message into `messages` and updates `sessions.updated_at`.
    pub fn save_message(&self, session_id: &str, msg: &StoredMessage) -> Result<()> {
        let now = if msg.created_at > 0 {
            msg.created_at
        } else {
            now_unix_secs()
        };
        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO messages (
                session_id, role, raw_content, thinking_content, thinking_duration_ms,
                thinking_tokens, reported_skills, actual_skills, audit_status, created_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ",
            rusqlite::params![
                session_id,
                msg.role,
                msg.raw_content,
                msg.thinking_content,
                msg.thinking_duration_ms as i64,
                msg.thinking_tokens as i64,
                msg.reported_skills,
                msg.actual_skills,
                msg.audit_status,
                now
            ],
        )?;
        conn.execute(
            "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
            rusqlite::params![session_id, now],
        )?;
        Ok(())
    }

    /// Lists all sessions ordered by `updated_at DESC` with message counts and exact byte sizes.
    pub fn list_sessions_with_sizes(&self) -> Result<Vec<SessionSummary>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "
            SELECT
                s.id,
                s.title,
                s.workspace_path,
                s.updated_at,
                COALESCE((SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id), 0) AS msg_count,
                COALESCE((
                    SELECT SUM(
                        LENGTH(CAST(m.raw_content AS BLOB)) +
                        LENGTH(CAST(m.thinking_content AS BLOB))
                    )
                    FROM messages m WHERE m.session_id = s.id
                ), 0) AS msg_bytes,
                COALESCE((
                    SELECT SUM(
                        LENGTH(CAST(c.partial_thinking AS BLOB)) +
                        LENGTH(CAST(c.partial_response AS BLOB)) +
                        LENGTH(CAST(c.active_skills_json AS BLOB)) +
                        LENGTH(CAST(c.pending_tools_json AS BLOB)) +
                        LENGTH(CAST(c.executed_tools_json AS BLOB))
                    )
                    FROM session_checkpoints c WHERE c.session_id = s.id
                ), 0) AS cp_bytes,
                COALESCE((
                    SELECT SUM(COALESCE(LENGTH(u.previous_content), 0))
                    FROM file_undo_snapshots u WHERE u.session_id = s.id
                ), 0) AS undo_bytes
            FROM sessions s
            ORDER BY s.updated_at DESC, s.id ASC
            ",
        )?;

        let rows = stmt.query_map([], |r| {
            let id: String = r.get(0)?;
            let title: String = r.get(1)?;
            let workspace_path: String = r.get(2)?;
            let updated_at: i64 = r.get(3)?;
            let msg_count: i64 = r.get(4)?;
            let msg_bytes: i64 = r.get(5)?;
            let cp_bytes: i64 = r.get(6)?;
            let undo_bytes: i64 = r.get(7)?;
            Ok((
                id,
                title,
                workspace_path,
                updated_at,
                msg_count,
                msg_bytes + cp_bytes + undo_bytes,
            ))
        })?;

        let mut out = Vec::new();
        for row in rows {
            let (id, title, workspace_path, updated_at, msg_count, db_bytes) = row?;
            let disk_bytes = self
                .sessions_dir
                .as_ref()
                .map(|root| dir_size_bytes(&root.join(&id)))
                .unwrap_or(0);
            out.push(SessionSummary {
                id,
                title,
                workspace_path,
                message_count: msg_count.max(0) as usize,
                size_bytes: (db_bytes.max(0) as u64).saturating_add(disk_bytes),
                updated_at,
            });
        }
        Ok(out)
    }

    /// Loads the latest `limit` messages for `session_id` in chronological order.
    pub fn load_session_messages(
        &self,
        session_id: &str,
        limit: usize,
    ) -> Result<Vec<StoredMessage>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "
            SELECT id, role, raw_content, thinking_content, thinking_duration_ms,
                   thinking_tokens, reported_skills, actual_skills, audit_status, created_at
            FROM messages
            WHERE session_id = ?1
            ORDER BY id DESC
            LIMIT ?2
            ",
        )?;
        let rows = stmt.query_map(rusqlite::params![session_id, limit as i64], |r| {
            Ok(StoredMessage {
                id: r.get(0)?,
                role: r.get(1)?,
                raw_content: r.get(2)?,
                thinking_content: r.get(3)?,
                thinking_duration_ms: r.get::<_, i64>(4)?.max(0) as u64,
                thinking_tokens: r.get::<_, i64>(5)?.max(0) as u32,
                reported_skills: r.get(6)?,
                actual_skills: r.get(7)?,
                audit_status: r.get(8)?,
                created_at: r.get(9)?,
            })
        })?;
        let mut msgs: Vec<StoredMessage> = rows.collect::<std::result::Result<Vec<_>, _>>()?;
        msgs.reverse();
        Ok(msgs)
    }

    /// Deletes a session (`ON DELETE CASCADE` removes messages, checkpoints, and undo snapshots),
    /// removes its per-session directory if present, and runs `PRAGMA incremental_vacuum(200)`.
    pub fn delete_session_and_reclaim(&self, session_id: &str) -> Result<()> {
        {
            let conn = self.lock_conn()?;
            conn.execute(
                "DELETE FROM sessions WHERE id = ?1",
                rusqlite::params![session_id],
            )?;
            conn.execute_batch("PRAGMA incremental_vacuum(200);")?;
        }
        if let Some(root) = &self.sessions_dir {
            let session_dir = root.join(session_id);
            if session_dir.exists() {
                let _ = std::fs::remove_dir_all(&session_dir);
            }
        }
        Ok(())
    }

    /// Returns the total byte size across all persisted sessions.
    pub fn total_sessions_size_bytes(&self) -> Result<u64> {
        let total = self
            .list_sessions_with_sizes()?
            .into_iter()
            .fold(0u64, |acc, s| acc.saturating_add(s.size_bytes));
        Ok(total)
    }
}
