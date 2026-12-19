//! Embedded SQLite + FTS5 store, checkpoints, undo snapshots, and self-healing memory.

pub mod checkpoints;
pub mod db;
pub mod episodic;
pub mod skill_learning;
pub mod undo;

pub use checkpoints::{ExecutedToolRecord, PendingToolCall, SessionCheckpoint};
pub use db::{
    now_unix_secs, sessions_root_dir, CalibratedModelRecord, MemoryError, MemoryStore, Result,
    SessionSummary, StoredMessage,
};
pub use episodic::{distill_to_token_budget, estimate_tokens, EpisodicLesson, PruneReport};
pub use skill_learning::{DocsCacheEntry, SkillCorrection, SkillStats};
pub use undo::FileUndoSnapshot;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn seed_session(store: &MemoryStore, id: &str) {
        store
            .upsert_session(
                id,
                "C:\\workspace\\demo",
                "hash_demo",
                "raksaka-qwen3.5:9b",
                "Test Session",
            )
            .expect("upsert_session");
    }

    #[test]
    fn schema_and_pragmas_initialize_cleanly() {
        let store = MemoryStore::open_in_memory().expect("open_in_memory");
        let conn = store.lock_conn().expect("lock");

        let cache_size: i64 = conn
            .pragma_query_value(None, "cache_size", |r| r.get(0))
            .expect("cache_size");
        assert_eq!(cache_size, -2000);

        let fk: i64 = conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .expect("foreign_keys");
        assert_eq!(fk, 1);

        let table_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN (
                    'sessions','messages','session_checkpoints','file_undo_snapshots',
                    'episodic_lessons','lessons_fts','skill_stats','skill_corrections',
                    'docs_cache','system_logs'
                )",
                [],
                |r| r.get(0),
            )
            .expect("table count");
        assert_eq!(table_count, 10);
    }

    #[test]
    fn checkpoint_roundtrip_and_idempotency_guard() {
        let store = MemoryStore::open_in_memory().expect("open");
        seed_session(&store, "sess-1");

        let cp = SessionCheckpoint {
            session_id: "sess-1".into(),
            lifecycle_state: "paused_for_break".into(),
            partial_thinking: "Checking Cargo.toml...".into(),
            partial_response: "I will update the module.".into(),
            active_skills: vec!["structural-code".into(), "spec-verify".into()],
            pending_tools: vec![PendingToolCall {
                call_id: "call-2".into(),
                name: "cargo_test".into(),
                args_json: "{}".into(),
            }],
            executed_tools: vec![ExecutedToolRecord {
                hash: "abc123".into(),
                name: "apply_patch".into(),
                summary: "Patched src/lib.rs".into(),
            }],
            model_was_unloaded: true,
            pause_reason: "thermal_break".into(),
            created_at: 1_700_000_000,
        };

        store.save_checkpoint(&cp).expect("save_checkpoint");
        let loaded = store
            .load_checkpoint("sess-1")
            .expect("load_checkpoint")
            .expect("some");
        assert_eq!(loaded, cp);
        assert!(loaded.is_tool_executed("abc123"));
        assert!(!loaded.is_tool_executed("xyz999"));

        assert!(store.delete_checkpoint("sess-1").expect("delete"));
        assert!(store.load_checkpoint("sess-1").expect("load").is_none());
    }

    #[test]
    fn episodic_fts5_bm25_recall_respects_top3_and_token_caps() {
        let store = MemoryStore::open_in_memory().expect("open");

        let long_lesson = "Always run cargo check before cargo test on Windows when editing workspace crates so compiler errors are caught fast without wasting thermal budget or memory.";
        store
            .distill_and_insert_lesson("ws1", "build_cmd", "cargo check build windows", long_lesson)
            .expect("insert 1");
        store
            .distill_and_insert_lesson(
                "*",
                "user_pref",
                "bahasa indonesia tuan damar",
                "Gunakan bahasa Indonesia yang ringkas dan sapa Tuan Damar.",
            )
            .expect("insert 2");
        store
            .distill_and_insert_lesson(
                "ws1",
                "fix_pattern",
                "cargo test fts5 sqlite",
                "Sanitize FTS5 MATCH queries before executing sqlite recall.",
            )
            .expect("insert 3");
        store
            .distill_and_insert_lesson(
                "ws1",
                "audit_note",
                "cargo clippy",
                "Run cargo clippy to catch unused imports.",
            )
            .expect("insert 4");
        store
            .distill_and_insert_lesson(
                "other_ws",
                "fix_pattern",
                "cargo build",
                "Other workspace lesson should not leak.",
            )
            .expect("insert 5");

        let recalled = store
            .recall_top_lessons("ws1", "cargo build windows fts5?")
            .expect("recall");

        assert!(!recalled.is_empty());
        assert!(recalled.len() <= 3);
        let total_tok: usize = recalled.iter().map(|l| estimate_tokens(&l.lesson_text)).sum();
        assert!(total_tok <= 250);
        for l in &recalled {
            assert!(estimate_tokens(&l.lesson_text) <= 40);
            assert!(l.workspace_hash == "ws1" || l.workspace_hash == "*");
        }
    }

    #[test]
    fn skill_stats_corrections_and_docs_cache_ttl() {
        let store = MemoryStore::open_in_memory().expect("open");
        store
            .record_skill_invocation("web-client", true, true)
            .expect("record 1");
        store
            .record_skill_invocation("web-client", false, true)
            .expect("record 2");

        let stats = store
            .get_skill_stats("web-client")
            .expect("get")
            .expect("some");
        assert_eq!(stats.total_invocations, 2);
        assert_eq!(stats.success_count, 1);
        assert_eq!(stats.failure_count, 1);
        assert_eq!(stats.audit_match_count, 2);

        store
            .record_skill_correction(
                "web-client",
                "missing --json flag",
                "Pass --json before URL\nSecond line ignored",
            )
            .expect("corr 1");
        store
            .record_skill_correction("web-client", "missing --json flag", "Pass --json before URL")
            .expect("corr 2");

        let corrs = store.get_skill_corrections("web-client").expect("get corr");
        assert_eq!(corrs.len(), 1);
        assert_eq!(corrs[0].hit_count, 2);
        assert!(!corrs[0].fix_instruction.contains('\n'));

        store
            .put_docs_cache("reqwest:0.12:stream", "Use bytes_stream()", Some(60))
            .expect("put cache");
        let now = now_unix_secs();
        assert!(store
            .get_docs_cache_at("reqwest:0.12:stream", now + 10)
            .expect("hit")
            .is_some());
        assert!(store
            .get_docs_cache_at("reqwest:0.12:stream", now + 120)
            .expect("expired")
            .is_none());
    }

    #[test]
    fn undo_snapshot_save_and_atomic_restore() {
        let store = MemoryStore::open_in_memory().expect("open");
        seed_session(&store, "sess-undo");

        let uniq = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("raksaka_undo_test_{uniq}"));
        fs::create_dir_all(&dir).expect("mkdir");

        let existing_file = dir.join("hello.txt");
        let created_file = dir.join("new_file.txt");

        fs::write(&existing_file, b"original content").expect("write orig");
        store
            .save_undo_snapshot(
                "sess-undo",
                7,
                existing_file.to_str().unwrap(),
                true,
                Some(b"original content"),
            )
            .expect("snap 1");
        store
            .save_undo_snapshot(
                "sess-undo",
                7,
                created_file.to_str().unwrap(),
                false,
                None,
            )
            .expect("snap 2");

        // Simulate tool edits
        fs::write(&existing_file, b"mutated content").expect("mutate");
        fs::write(&created_file, b"brand new").expect("create");

        assert_eq!(
            store.get_latest_undo_turn_id("sess-undo").expect("turn"),
            Some(7)
        );
        let restored = store.restore_turn("sess-undo", 7).expect("restore");
        assert_eq!(restored.len(), 2);
        assert_eq!(fs::read(&existing_file).unwrap(), b"original content");
        assert!(!created_file.exists());
        assert_eq!(
            store.get_latest_undo_turn_id("sess-undo").expect("turn"),
            None
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_and_vacuum_enforces_retention_limits() {
        let store = MemoryStore::open_in_memory().expect("open");
        seed_session(&store, "sess-prune");

        // Insert an old checkpoint (15 days ago)
        let now = 2_000_000_000i64;
        let old_cp = SessionCheckpoint {
            session_id: "sess-prune".into(),
            lifecycle_state: "paused_for_break".into(),
            partial_thinking: String::new(),
            partial_response: String::new(),
            active_skills: vec![],
            pending_tools: vec![],
            executed_tools: vec![],
            model_was_unloaded: false,
            pause_reason: "user_click".into(),
            created_at: now - (15 * 24 * 60 * 60),
        };
        store.save_checkpoint(&old_cp).expect("save old cp");

        // Insert 35 turns of undo snapshots
        for turn in 1..=35 {
            store
                .save_undo_snapshot("sess-prune", turn, "a.rs", true, Some(b"x"))
                .expect("snap");
        }

        let report = store.prune_and_vacuum_at(now).expect("prune");
        assert_eq!(report.checkpoints_pruned, 1);
        assert_eq!(report.undo_snapshots_pruned, 5);
    }

    #[test]
    fn app_settings_and_onboarding_profile_persist() {
        let store = MemoryStore::open_in_memory().expect("open");

        assert_eq!(store.get_setting("missing").expect("get"), None);
        assert_eq!(store.get_user_name().expect("user_name"), None);
        assert!(!store.is_onboarding_completed().expect("onboarding"));

        store.set_user_name("  Damar  ").expect("set_user_name");
        assert_eq!(
            store.get_user_name().expect("user_name"),
            Some("Damar".to_string())
        );

        store.set_onboarding_completed(true).expect("set_onboarding");
        assert!(store.is_onboarding_completed().expect("onboarding"));

        store.set_onboarding_completed(false).expect("unset_onboarding");
        assert!(!store.is_onboarding_completed().expect("onboarding"));
    }

    #[test]
    fn calibrated_models_registry_detects_match_and_staleness() {
        let store = MemoryStore::open_in_memory().expect("open");

        let rec = CalibratedModelRecord {
            base_model: "huihui_ai/qwen3.5-abliterated:9b".into(),
            provider: "ollama".into(),
            calibrated_model_name: "raksaka-qwen3.5:9b".into(),
            rules_sha256: "sha_v1".into(),
            user_name: "Damar".into(),
            smoke_test_passed: true,
            calibrated_at: 1_700_000_000,
        };
        store.upsert_calibrated_model(&rec).expect("upsert");

        let loaded = store
            .get_calibrated_model("huihui_ai/qwen3.5-abliterated:9b", "ollama")
            .expect("get")
            .expect("some");
        assert_eq!(loaded, rec);
        assert_eq!(store.list_calibrated_models().expect("list").len(), 1);

        assert!(store
            .is_model_calibrated(
                "huihui_ai/qwen3.5-abliterated:9b",
                "ollama",
                "sha_v1",
                "Damar",
            )
            .expect("is_cal"));

        // Stale when user_name or rules_sha256 changes
        assert!(!store
            .is_model_calibrated(
                "huihui_ai/qwen3.5-abliterated:9b",
                "ollama",
                "sha_v1",
                "OtherUser",
            )
            .expect("stale user"));
        assert!(!store
            .is_model_calibrated(
                "huihui_ai/qwen3.5-abliterated:9b",
                "ollama",
                "sha_v2",
                "Damar",
            )
            .expect("stale rules"));
    }

    #[test]
    fn session_persistence_sizes_load_and_clean_delete() {
        let uniq = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sessions_dir = std::env::temp_dir().join(format!("raksaka_sessions_test_{uniq}"));
        let store = MemoryStore::open_in_memory()
            .expect("open")
            .with_sessions_dir(sessions_dir.clone());

        // Emoji-heavy title longer than 60 chars must never panic on UTF-8 boundary
        let emoji_title = "🚀🔥😎 Fix UTF-8 boundary crash in Raksaka Code v1.0.3 🧠⚡✅🇮🇩👨‍💻🎉✨";
        store
            .ensure_session("sess-emoji", "C:\\repo\\raksaka", "raksaka-qwen3.5:9b", emoji_title)
            .expect("ensure_session");

        // Save 3 messages
        for idx in 1..=3 {
            store
                .save_message(
                    "sess-emoji",
                    &StoredMessage {
                        id: 0,
                        role: if idx % 2 == 1 { "user" } else { "assistant" }.into(),
                        raw_content: format!("Message #{idx} 🚀"),
                        thinking_content: if idx == 2 {
                            "Thinking... 🧠".into()
                        } else {
                            String::new()
                        },
                        thinking_duration_ms: 120,
                        thinking_tokens: 4,
                        reported_skills: "systematic-debug".into(),
                        actual_skills: "systematic-debug".into(),
                        audit_status: "verified".into(),
                        created_at: 1_700_000_000 + idx,
                    },
                )
                .expect("save_message");
        }

        // Add an attachment file in the session's disk directory
        let sess_disk = sessions_dir.join("sess-emoji");
        fs::create_dir_all(&sess_disk).expect("mkdir");
        fs::write(sess_disk.join("thumb.png"), vec![1u8; 256]).expect("write");

        let loaded = store
            .load_session_messages("sess-emoji", 2)
            .expect("load_session_messages");
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].raw_content, "Message #2 🚀");
        assert_eq!(loaded[1].raw_content, "Message #3 🚀");

        let summaries = store.list_sessions_with_sizes().expect("list_sessions");
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].title.chars().count(), 60);
        assert_eq!(summaries[0].message_count, 3);
        assert!(summaries[0].size_bytes >= 256);
        assert_eq!(
            store.total_sessions_size_bytes().expect("total"),
            summaries[0].size_bytes
        );

        // Delete & reclaim
        store
            .delete_session_and_reclaim("sess-emoji")
            .expect("delete_session");
        assert!(store.list_sessions_with_sizes().expect("empty").is_empty());
        assert_eq!(store.total_sessions_size_bytes().expect("zero"), 0);
        assert!(!sess_disk.exists());

        let _ = fs::remove_dir_all(&sessions_dir);
    }
}
