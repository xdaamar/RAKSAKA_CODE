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
}

impl MemoryStore {
    /// Opens (or creates) the production database at `%LOCALAPPDATA%\RaksakaCode\raksaka.db`.
    pub fn open_default() -> Result<Self> {
        let local_app_data =
            std::env::var_os("LOCALAPPDATA").ok_or(MemoryError::MissingAppData)?;
        let db_path = PathBuf::from(local_app_data)
            .join("RaksakaCode")
            .join("raksaka.db");
        Self::open_at_path(&db_path)
    }

    /// Opens (or creates) a SQLite database at the given file path.
    pub fn open_at_path(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        Self::init_connection(conn)
    }

    /// Opens an in-memory SQLite database for unit and integration tests.
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init_connection(conn)
    }

    fn init_connection(conn: Connection) -> Result<Self> {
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
}
