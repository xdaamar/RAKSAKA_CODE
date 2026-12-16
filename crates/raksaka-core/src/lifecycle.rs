use crate::events::AgentLifecycleState;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

pub const MAX_PAUSE_DISK_WAIT_MS: u64 = 20;
pub const LOOP_BREAKER_THRESHOLD: usize = 3;

/// Coordinates atomic disk-write barriers so `PausePending` waits up to 20ms
/// before transitioning to `PausedForBreak` (0% file corruption).
#[derive(Clone, Default)]
pub struct DiskWriteBarrier {
    writing: Arc<AtomicBool>,
    done_notify: Arc<Notify>,
}

impl DiskWriteBarrier {
    pub fn begin_write(&self) -> DiskWriteGuard {
        self.writing.store(true, Ordering::SeqCst);
        DiskWriteGuard {
            writing: Arc::clone(&self.writing),
            done_notify: Arc::clone(&self.done_notify),
        }
    }

    pub fn is_writing(&self) -> bool {
        self.writing.load(Ordering::SeqCst)
    }

    /// Wait up to `MAX_PAUSE_DISK_WAIT_MS` (20ms) for any active atomic write to finish.
    pub async fn wait_for_atomic_write(&self) -> bool {
        if !self.is_writing() {
            return true;
        }
        let notified = self.done_notify.notified();
        if !self.is_writing() {
            return true;
        }
        let _ = tokio::time::timeout(Duration::from_millis(MAX_PAUSE_DISK_WAIT_MS), notified).await;
        !self.is_writing()
    }
}

pub struct DiskWriteGuard {
    writing: Arc<AtomicBool>,
    done_notify: Arc<Notify>,
}

impl Drop for DiskWriteGuard {
    fn drop(&mut self) {
        self.writing.store(false, Ordering::SeqCst);
        self.done_notify.notify_waiters();
    }
}

/// Lifecycle state machine for the Raksaka agent engine.
pub struct LifecycleMachine {
    state: AgentLifecycleState,
    barrier: DiskWriteBarrier,
}

impl Default for LifecycleMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl LifecycleMachine {
    pub fn new() -> Self {
        Self {
            state: AgentLifecycleState::Idle,
            barrier: DiskWriteBarrier::default(),
        }
    }

    pub fn state(&self) -> AgentLifecycleState {
        self.state
    }

    pub fn barrier(&self) -> &DiskWriteBarrier {
        &self.barrier
    }

    pub fn transition(&mut self, next: AgentLifecycleState) {
        self.state = next;
    }

    /// Safely transition into `PausePending`, wait <=20ms for any in-flight atomic disk write,
    /// then settle into `PausedForBreak`.
    pub async fn request_pause<F>(&mut self, mut on_state: F) -> bool
    where
        F: FnMut(AgentLifecycleState),
    {
        self.state = AgentLifecycleState::PausePending;
        on_state(self.state);
        let clean = self.barrier.wait_for_atomic_write().await;
        self.state = AgentLifecycleState::PausedForBreak;
        on_state(self.state);
        clean
    }

    pub fn begin_resume<F>(&mut self, mut on_state: F)
    where
        F: FnMut(AgentLifecycleState),
    {
        self.state = AgentLifecycleState::Resuming;
        on_state(self.state);
    }
}

/// Record of a single executed tool persisted in `session_checkpoints.executed_tools_json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutedToolRecord {
    pub call_hash: String,
    pub tool_name: String,
    pub summary: String,
    pub succeeded: bool,
}

/// Idempotency Guard preventing re-execution of already-completed tools on Resume (PRD FR-07.4).
#[derive(Debug, Clone, Default)]
pub struct IdempotencyGuard {
    records: Vec<ExecutedToolRecord>,
}

impl IdempotencyGuard {
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        if json.trim().is_empty() {
            return Ok(Self::default());
        }
        let records: Vec<ExecutedToolRecord> = serde_json::from_str(json)?;
        Ok(Self { records })
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(&self.records)
    }

    pub fn compute_call_hash(tool_name: &str, normalized_args: &str) -> String {
        fnv1a_hex(&format!("{}\n{}", tool_name.trim(), normalized_args.trim()))
    }

    pub fn is_already_executed(&self, tool_name: &str, normalized_args: &str) -> bool {
        let h = Self::compute_call_hash(tool_name, normalized_args);
        self.records.iter().any(|r| r.call_hash == h && r.succeeded)
    }

    pub fn record_execution(&mut self, tool_name: &str, normalized_args: &str, summary: &str, succeeded: bool) {
        let call_hash = Self::compute_call_hash(tool_name, normalized_args);
        if !self.records.iter().any(|r| r.call_hash == call_hash) {
            self.records.push(ExecutedToolRecord {
                call_hash,
                tool_name: tool_name.to_string(),
                summary: summary.to_string(),
                succeeded,
            });
        }
    }

    pub fn format_resume_block(&self) -> Option<String> {
        if self.records.is_empty() {
            return None;
        }
        let mut lines = vec!["[ALREADY_EXECUTED_TOOLS]".to_string()];
        for r in &self.records {
            let status = if r.succeeded { "OK" } else { "ERR" };
            lines.push(format!("- {} [{}] ({}): {}", r.tool_name, r.call_hash, status, r.summary));
        }
        Some(lines.join("\n"))
    }

    pub fn records(&self) -> &[ExecutedToolRecord] {
        &self.records
    }
}

/// Anti-hallucination Loop Breaker (PRD FR-08.3): trips when >= 3 identical
/// `(tool_name, normalized_args, error_signature)` hashes occur in a single turn.
#[derive(Debug, Default)]
pub struct LoopBreaker {
    counts: HashMap<String, usize>,
}

impl LoopBreaker {
    pub fn record_failure(
        &mut self,
        tool_name: &str,
        normalized_args: &str,
        error_signature: &str,
    ) -> Option<String> {
        let hash = fnv1a_hex(&format!(
            "{}\n{}\n{}",
            tool_name.trim(),
            normalized_args.trim(),
            error_signature.trim()
        ));
        let entry = self.counts.entry(hash.clone()).or_insert(0);
        *entry += 1;
        if *entry >= LOOP_BREAKER_THRESHOLD {
            Some(hash)
        } else {
            None
        }
    }

    pub fn reset(&mut self) {
        self.counts.clear();
    }
}

/// Deterministic 64-bit FNV-1a hex digest (stable across process restarts).
pub fn fnv1a_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in input.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn pause_pending_waits_for_atomic_write_within_20ms() {
        let mut machine = LifecycleMachine::new();
        let barrier = machine.barrier().clone();

        let guard = barrier.begin_write();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(5)).await;
            drop(guard);
        });

        let mut states = Vec::new();
        let clean = machine.request_pause(|s| states.push(s)).await;
        assert!(clean);
        assert_eq!(
            states,
            vec![
                AgentLifecycleState::PausePending,
                AgentLifecycleState::PausedForBreak
            ]
        );
    }

    #[test]
    fn idempotency_guard_prevents_duplicate_execution() {
        let mut guard = IdempotencyGuard::default();
        guard.record_execution("apply_patch", "src/lib.rs:10", "Patched 3 lines", true);
        let json = guard.to_json().unwrap();

        let restored = IdempotencyGuard::from_json(&json).unwrap();
        assert!(restored.is_already_executed("apply_patch", "src/lib.rs:10"));
        assert!(!restored.is_already_executed("apply_patch", "src/main.rs:1"));
        let block = restored.format_resume_block().unwrap();
        assert!(block.contains("[ALREADY_EXECUTED_TOOLS]"));
        assert!(block.contains("Patched 3 lines"));
    }

    #[test]
    fn loop_breaker_trips_at_three_identical_failures() {
        let mut lb = LoopBreaker::default();
        assert!(lb.record_failure("shell_exec", "cargo test", "E0308").is_none());
        assert!(lb.record_failure("shell_exec", "cargo test", "E0308").is_none());
        let tripped = lb.record_failure("shell_exec", "cargo test", "E0308");
        assert!(tripped.is_some());
    }
}
