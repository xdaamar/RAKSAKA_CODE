use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AtomicFsError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Undo store error: {0}")]
    UndoStore(String),
    #[error("No undo snapshots found for session '{0}'")]
    NothingToUndo(String),
}

/// Snapshot entry representing a file's state before a turn modified it.
#[derive(Debug, Clone)]
pub struct UndoSnapshotEntry {
    pub file_path: PathBuf,
    /// `None` if the file did not exist before the edit (undo will delete it).
    pub original_bytes: Option<Vec<u8>>,
}

/// Abstraction for storing & restoring pre-edit file snapshots (backed by `raksaka-memory` in production).
pub trait UndoSnapshotStore: Send + Sync {
    fn save_snapshot(
        &self,
        session_id: &str,
        turn_id: i64,
        file_path: &Path,
        original_bytes: Option<&[u8]>,
    ) -> Result<(), String>;

    fn take_last_turn_snapshots(
        &self,
        session_id: &str,
    ) -> Result<Option<(i64, Vec<UndoSnapshotEntry>)>, String>;
}

type TurnSnapshots = (i64, Vec<UndoSnapshotEntry>);
type SessionUndoMap = HashMap<String, Vec<TurnSnapshots>>;

/// Thread-safe in-memory undo store for unit tests and standalone usage.
#[derive(Default)]
pub struct InMemoryUndoStore {
    inner: Mutex<SessionUndoMap>,
}

impl UndoSnapshotStore for InMemoryUndoStore {
    fn save_snapshot(
        &self,
        session_id: &str,
        turn_id: i64,
        file_path: &Path,
        original_bytes: Option<&[u8]>,
    ) -> Result<(), String> {
        let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
        let turns = guard.entry(session_id.to_string()).or_default();
        let entry = UndoSnapshotEntry {
            file_path: file_path.to_path_buf(),
            original_bytes: original_bytes.map(|b| b.to_vec()),
        };
        if let Some((_, list)) = turns.iter_mut().find(|(t, _)| *t == turn_id) {
            // Preserve the earliest pre-turn state if the same file is patched twice in one turn
            if !list.iter().any(|e| e.file_path == file_path) {
                list.push(entry);
            }
        } else {
            turns.push((turn_id, vec![entry]));
        }
        Ok(())
    }

    fn take_last_turn_snapshots(
        &self,
        session_id: &str,
    ) -> Result<Option<(i64, Vec<UndoSnapshotEntry>)>, String> {
        let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
        Ok(guard.get_mut(session_id).and_then(|turns| turns.pop()))
    }
}

/// Adapter connecting `raksaka-tools` atomic patching with `raksaka-memory::MemoryStore`.
pub struct MemoryUndoAdapter<'a>(pub &'a raksaka_memory::MemoryStore);

impl UndoSnapshotStore for MemoryUndoAdapter<'_> {
    fn save_snapshot(
        &self,
        session_id: &str,
        turn_id: i64,
        file_path: &Path,
        original_bytes: Option<&[u8]>,
    ) -> Result<(), String> {
        self.0
            .save_undo_snapshot(
                session_id,
                turn_id,
                &file_path.to_string_lossy(),
                original_bytes.is_some(),
                original_bytes,
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn take_last_turn_snapshots(
        &self,
        session_id: &str,
    ) -> Result<Option<(i64, Vec<UndoSnapshotEntry>)>, String> {
        let Some(turn_id) = self
            .0
            .get_latest_undo_turn_id(session_id)
            .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        let snaps = self
            .0
            .get_turn_snapshots(session_id, turn_id)
            .map_err(|e| e.to_string())?;
        let entries = snaps
            .into_iter()
            .map(|s| UndoSnapshotEntry {
                file_path: PathBuf::from(s.file_path),
                original_bytes: if s.existed_before {
                    Some(s.previous_content.unwrap_or_default())
                } else {
                    None
                },
            })
            .collect();
        Ok(Some((turn_id, entries)))
    }
}

/// 1-Click Undo Last Turn backed directly by `raksaka-memory::MemoryStore`.
pub fn undo_last_turn_db(
    store: &raksaka_memory::MemoryStore,
    session_id: &str,
) -> Result<(i64, Vec<PathBuf>), AtomicFsError> {
    let turn_id = store
        .get_latest_undo_turn_id(session_id)
        .map_err(|e| AtomicFsError::UndoStore(e.to_string()))?
        .ok_or_else(|| AtomicFsError::NothingToUndo(session_id.to_string()))?;
    let restored = store
        .restore_turn(session_id, turn_id)
        .map_err(|e| AtomicFsError::UndoStore(e.to_string()))?;
    Ok((turn_id, restored.into_iter().map(PathBuf::from).collect()))
}

/// Atomically write `bytes` to `target` using a two-phase `<file>.raksaka.tmp` -> `fs::rename`.
pub fn atomic_write_bytes(target: &Path, bytes: &[u8]) -> Result<(), AtomicFsError> {
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let tmp_path = tmp_path_for(target);
    let write_result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(AtomicFsError::Io(err));
    }

    if let Err(err) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(AtomicFsError::Io(err));
    }

    Ok(())
}

/// Two-phase atomic patch: records pre-edit snapshot in `store`, writes `<file>.raksaka.tmp`,
/// and atomically renames to `target`.
pub fn apply_patch_atomic(
    store: &dyn UndoSnapshotStore,
    session_id: &str,
    turn_id: i64,
    target: &Path,
    new_content: &[u8],
) -> Result<(), AtomicFsError> {
    let original = if target.exists() {
        Some(fs::read(target)?)
    } else {
        None
    };

    store
        .save_snapshot(session_id, turn_id, target, original.as_deref())
        .map_err(AtomicFsError::UndoStore)?;

    atomic_write_bytes(target, new_content)
}

/// 1-Click Undo Last Turn: atomically restores every file modified in the most recent turn.
pub fn undo_last_turn(
    store: &dyn UndoSnapshotStore,
    session_id: &str,
) -> Result<(i64, Vec<PathBuf>), AtomicFsError> {
    let (turn_id, entries) = store
        .take_last_turn_snapshots(session_id)
        .map_err(AtomicFsError::UndoStore)?
        .ok_or_else(|| AtomicFsError::NothingToUndo(session_id.to_string()))?;

    let mut restored_paths = Vec::with_capacity(entries.len());
    for entry in entries {
        match entry.original_bytes {
            Some(bytes) => atomic_write_bytes(&entry.file_path, &bytes)?,
            None => {
                if entry.file_path.exists() {
                    fs::remove_file(&entry.file_path)?;
                }
            }
        }
        restored_paths.push(entry.file_path);
    }

    Ok((turn_id, restored_paths))
}

fn tmp_path_for(target: &Path) -> PathBuf {
    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    target.with_file_name(format!("{file_name}.raksaka.tmp"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("raksaka_fs_test_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn atomic_write_and_undo_last_turn() {
        let dir = temp_dir("undo");
        let existing = dir.join("hello.rs");
        let created = dir.join("new_file.rs");
        fs::write(&existing, b"fn old() {}\n").unwrap();

        let store = InMemoryUndoStore::default();
        apply_patch_atomic(&store, "sess-1", 1, &existing, b"fn new_v1() {}\n").unwrap();
        apply_patch_atomic(&store, "sess-1", 1, &existing, b"fn new_v2() {}\n").unwrap();
        apply_patch_atomic(&store, "sess-1", 1, &created, b"pub fn added() {}\n").unwrap();

        assert_eq!(fs::read_to_string(&existing).unwrap(), "fn new_v2() {}\n");
        assert!(created.exists());
        assert!(!tmp_path_for(&existing).exists());

        let (turn_id, restored) = undo_last_turn(&store, "sess-1").unwrap();
        assert_eq!(turn_id, 1);
        assert_eq!(restored.len(), 2);
        assert_eq!(fs::read_to_string(&existing).unwrap(), "fn old() {}\n");
        assert!(!created.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
