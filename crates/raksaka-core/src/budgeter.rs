use serde::{Deserialize, Serialize};

pub const DEFAULT_NUM_CTX: u32 = 8192;
pub const LOW_RAM_NUM_CTX: u32 = 4096;
pub const LOW_RAM_THRESHOLD_MB: u64 = 1843; // 1.8 GB
pub const AUTO_COMPACT_RATIO: f32 = 0.75;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PromptRole {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptMessage {
    pub role: PromptRole,
    pub content: String,
    pub is_completed_tool_output: bool,
}

impl PromptMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: PromptRole::System,
            content: content.into(),
            is_completed_tool_output: false,
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: PromptRole::User,
            content: content.into(),
            is_completed_tool_output: false,
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: PromptRole::Assistant,
            content: content.into(),
            is_completed_tool_output: false,
        }
    }

    pub fn tool(content: impl Into<String>, completed: bool) -> Self {
        Self {
            role: PromptRole::Tool,
            content: content.into(),
            is_completed_tool_output: completed,
        }
    }
}

/// Rough, fast token estimator (~4 chars per token + 4 tokens per message framing).
pub fn estimate_tokens(text: &str) -> u32 {
    let chars = text.chars().count() as u32;
    (chars.saturating_add(3)) / 4
}

pub fn estimate_messages_tokens(messages: &[PromptMessage]) -> u32 {
    messages
        .iter()
        .map(|m| estimate_tokens(&m.content) + 4)
        .sum()
}

/// Dynamic `num_ctx` selector (PRD FR-05.3): `8192` normally, `4096` when RAM < 1.8 GB.
pub fn select_num_ctx(ram_avail_mb: u64) -> u32 {
    if ram_avail_mb < LOW_RAM_THRESHOLD_MB {
        LOW_RAM_NUM_CTX
    } else {
        DEFAULT_NUM_CTX
    }
}

pub struct ContextBudgeter {
    pub num_ctx: u32,
}

impl Default for ContextBudgeter {
    fn default() -> Self {
        Self {
            num_ctx: DEFAULT_NUM_CTX,
        }
    }
}

impl ContextBudgeter {
    pub fn for_ram(ram_avail_mb: u64) -> Self {
        Self {
            num_ctx: select_num_ctx(ram_avail_mb),
        }
    }

    pub fn update_for_ram(&mut self, ram_avail_mb: u64) -> u32 {
        self.num_ctx = select_num_ctx(ram_avail_mb);
        self.num_ctx
    }

    pub fn compaction_trigger_tokens(&self) -> u32 {
        (self.num_ctx as f32 * AUTO_COMPACT_RATIO) as u32
    }

    pub fn needs_compaction(&self, messages: &[PromptMessage]) -> bool {
        estimate_messages_tokens(messages) >= self.compaction_trigger_tokens()
    }

    /// KV-Cache Safe Prompt Assembly (PRD FR-05.2):
    /// `[0]` Static Baked SYSTEM (never mutated)
    /// `[1]` Injected System Addendum (Active Micro-SKILLs + Top-3 Episodic + Corrections)
    /// `[2]` Compacted History Summary (if any)
    /// `[3..]` Recent Sliding Window Messages + Current User Turn
    pub fn assemble_kv_safe_prompt(
        &self,
        static_system_index0: &str,
        system_addendum: Option<&str>,
        compacted_summary: Option<&str>,
        history_and_current: &[PromptMessage],
    ) -> Vec<PromptMessage> {
        let mut out = Vec::with_capacity(history_and_current.len() + 3);
        if !static_system_index0.trim().is_empty() {
            out.push(PromptMessage::system(static_system_index0));
        }

        if let Some(addendum) = system_addendum {
            if !addendum.trim().is_empty() {
                out.push(PromptMessage::system(addendum));
            }
        }

        if let Some(summary) = compacted_summary {
            if !summary.trim().is_empty() {
                out.push(PromptMessage::system(format!(
                    "[COMPACTED_HISTORY]\n{}",
                    summary.trim()
                )));
            }
        }

        let mut working: Vec<PromptMessage> = history_and_current.to_vec();
        if self.needs_compaction(&[out.as_slice(), working.as_slice()].concat()) {
            working = compact_old_tool_outputs(&working);
        }

        out.extend(working);
        out
    }
}

/// Auto-Compaction @ 75% budget (PRD FR-05.3):
/// Summarizes old completed tool outputs into 1–2 dense lines without removing the last message.
pub fn compact_old_tool_outputs(messages: &[PromptMessage]) -> Vec<PromptMessage> {
    if messages.len() <= 1 {
        return messages.to_vec();
    }

    let last_idx = messages.len() - 1;
    messages
        .iter()
        .enumerate()
        .map(|(idx, msg)| {
            if idx < last_idx && msg.role == PromptRole::Tool && msg.is_completed_tool_output {
                let first_line = msg
                    .content
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("completed");
                let dense: String = first_line.chars().take(140).collect();
                PromptMessage::tool(format!("[Compacted tool output] {dense}"), true)
            } else {
                msg.clone()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_num_ctx_switches_at_1843_mb() {
        assert_eq!(select_num_ctx(2048), 8192);
        assert_eq!(select_num_ctx(1843), 8192);
        assert_eq!(select_num_ctx(1842), 4096);
        assert_eq!(select_num_ctx(900), 4096);
    }

    #[test]
    fn kv_cache_assembly_keeps_index_0_static_and_compacts_at_75_percent() {
        let budgeter = ContextBudgeter::for_ram(1200); // num_ctx = 4096, 75% = 3072
        let big_tool_output = "ok line\n".repeat(1800); // ~3600 tokens
        let history = vec![
            PromptMessage::user("cek file"),
            PromptMessage::tool(big_tool_output, true),
            PromptMessage::user("lanjutkan"),
        ];

        let assembled = budgeter.assemble_kv_safe_prompt(
            "BAKED_STATIC_CONSTITUTION",
            Some("ACTIVE_SKILL: systematic-debug"),
            None,
            &history,
        );

        assert_eq!(assembled[0].role, PromptRole::System);
        assert_eq!(assembled[0].content, "BAKED_STATIC_CONSTITUTION");
        assert!(assembled[1].content.contains("ACTIVE_SKILL"));
        // Tool output was compacted, last message preserved verbatim
        let compacted_tool = assembled.iter().find(|m| m.role == PromptRole::Tool).unwrap();
        assert!(compacted_tool.content.starts_with("[Compacted tool output]"));
        assert_eq!(assembled.last().unwrap().content, "lanjutkan");
    }

    #[test]
    fn empty_index0_system_is_omitted_for_baked_ollama_models() {
        let budgeter = ContextBudgeter::default();
        let history = vec![PromptMessage::user("halo")];
        let assembled = budgeter.assemble_kv_safe_prompt("", Some("ACTIVE_SKILL: git-ops"), None, &history);
        assert_eq!(assembled.len(), 2);
        assert_eq!(assembled[0].role, PromptRole::System);
        assert_eq!(assembled[0].content, "ACTIVE_SKILL: git-ops");
        assert_eq!(assembled[1].role, PromptRole::User);
    }
}
