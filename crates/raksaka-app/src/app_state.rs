use std::collections::VecDeque;
use std::path::PathBuf;

use raksaka_core::events::{
    AgentLifecycleState, FormattedDelta, HardwareSnapshot, HealthAlertPayload, HealthLevel,
    PaceMode, SkillAuditResult, StructuredLogEntry, TempSource, ToolApprovalCard,
};
use windows::Win32::Foundation::RECT;

use crate::formatter::{MdToPlainStreamFormatter, ThinkStreamInterceptor, ThinkVisibility};

pub const MAX_CHAT_BUBBLES: usize = 40;
pub const MAX_LOG_ENTRIES: usize = 500;
pub const MAX_TELEMETRY_SAMPLES: usize = 180;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Workspace,
    Monitor,
    RulesSkills,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BubbleRole {
    User,
    Assistant,
    SystemNotice,
}

#[derive(Debug, Clone)]
pub enum BubbleBlock {
    PlainText(String),
    Heading(String),
    Bullet(String),
    CodeBox { lang: String, raw_code: String },
}

#[derive(Debug)]
pub struct ChatBubble {
    pub id: u64,
    pub role: BubbleRole,
    pub think: ThinkStreamInterceptor,
    pub think_vis: ThinkVisibility,
    pub blocks: Vec<BubbleBlock>,
    pub audit_result: Option<SkillAuditResult>,
    pub image_attachment: Option<PathBuf>,
    formatter: MdToPlainStreamFormatter,
}

impl ChatBubble {
    pub fn new_user(id: u64, text: String, image_attachment: Option<PathBuf>) -> Self {
        Self {
            id,
            role: BubbleRole::User,
            think: ThinkStreamInterceptor::new(),
            think_vis: ThinkVisibility::new(false),
            blocks: vec![BubbleBlock::PlainText(text)],
            audit_result: None,
            image_attachment,
            formatter: MdToPlainStreamFormatter::new(),
        }
    }

    pub fn new_assistant(id: u64, global_think_visible: bool) -> Self {
        Self {
            id,
            role: BubbleRole::Assistant,
            think: ThinkStreamInterceptor::new(),
            think_vis: ThinkVisibility::new(global_think_visible),
            blocks: Vec::new(),
            audit_result: None,
            image_attachment: None,
            formatter: MdToPlainStreamFormatter::new(),
        }
    }

    pub fn new_notice(id: u64, text: String) -> Self {
        Self {
            id,
            role: BubbleRole::SystemNotice,
            think: ThinkStreamInterceptor::new(),
            think_vis: ThinkVisibility::new(false),
            blocks: vec![BubbleBlock::PlainText(text)],
            audit_result: None,
            image_attachment: None,
            formatter: MdToPlainStreamFormatter::new(),
        }
    }

    pub fn apply_formatted_delta(&mut self, delta: FormattedDelta) {
        match delta {
            FormattedDelta::PlainText(s) => {
                // Run raw text deltas through 64-byte lookahead Markdown->Plaintext formatter.
                let parsed = self.formatter.push_chunk(&s);
                for item in parsed {
                    self.push_formatted_block(item);
                }
            }
            other => self.push_formatted_block(other),
        }
    }

    fn push_formatted_block(&mut self, delta: FormattedDelta) {
        match delta {
            FormattedDelta::PlainText(s) => {
                if let Some(BubbleBlock::PlainText(prev)) = self.blocks.last_mut() {
                    prev.push_str(&s);
                } else {
                    self.blocks.push(BubbleBlock::PlainText(s));
                }
            }
            FormattedDelta::Heading(h) => {
                self.blocks.push(BubbleBlock::Heading(h));
            }
            FormattedDelta::BulletItem(b) => {
                self.blocks.push(BubbleBlock::Bullet(b));
            }
            FormattedDelta::CodeBlockStart { lang } => {
                self.blocks.push(BubbleBlock::CodeBox {
                    lang,
                    raw_code: String::new(),
                });
            }
            FormattedDelta::CodeBlockLine(line) => {
                if let Some(BubbleBlock::CodeBox { raw_code, .. }) = self.blocks.last_mut() {
                    if !raw_code.is_empty() {
                        raw_code.push('\n');
                    }
                    raw_code.push_str(&line);
                }
            }
            FormattedDelta::CodeBlockEnd { full_raw_code } => {
                if let Some(BubbleBlock::CodeBox { raw_code, .. }) = self.blocks.last_mut() {
                    *raw_code = full_raw_code;
                }
            }
        }
    }

    pub fn finish_stream(&mut self) {
        let leftover = self.think.finish();
        if !leftover.is_empty() {
            let parsed = self.formatter.push_chunk(&leftover);
            for d in parsed {
                self.push_formatted_block(d);
            }
        }
        let flushed = self.formatter.finish();
        for d in flushed {
            self.push_formatted_block(d);
        }
    }
}

#[derive(Debug, Clone)]
pub struct SkillUiEntry {
    pub id: &'static str,
    pub description: &'static str,
    pub enabled: bool,
    pub cli_available: bool,
}

#[derive(Debug, Clone)]
pub enum HitAction {
    SelectTab(ActiveTab),
    ToggleThinkingGlobal,
    ToggleThinkingMessage(u64),
    TogglePaceMode,
    PauseBreak,
    Resume,
    UnloadModel,
    UndoTurn,
    RunCalibration,
    ImportImage,
    ClearImage,
    SendPrompt,
    CopyCode { bubble_id: u64, block_idx: usize },
    ApproveTool { call_id: String, approved: bool },
    ToggleSkill(String),
    ReprobeSkills,
}

#[derive(Debug, Clone)]
pub struct HitTarget {
    pub rect: RECT,
    pub action: HitAction,
}

pub struct AppState {
    pub active_tab: ActiveTab,
    pub session_id: String,
    pub workspace_path: PathBuf,
    pub model_name: String,
    pub model_vision_supported: bool,
    pub needs_calibration: bool,
    pub calibration_status: Option<String>,

    pub lifecycle: AgentLifecycleState,
    pub pace_mode: PaceMode,
    pub thinking_visible_global: bool,

    pub bubbles: VecDeque<ChatBubble>,
    pub next_bubble_id: u64,
    pub chat_scroll_offset: i32,
    pub pending_approval: Option<ToolApprovalCard>,
    pub pending_image: Option<PathBuf>,
    pub toast_message: Option<String>,

    pub hardware: HardwareSnapshot,
    pub telemetry_history: VecDeque<HardwareSnapshot>,
    pub health_alert: Option<HealthAlertPayload>,
    pub logs: VecDeque<StructuredLogEntry>,
    pub skills: Vec<SkillUiEntry>,

    pub hit_targets: Vec<HitTarget>,
}

impl AppState {
    pub fn new(workspace_path: PathBuf) -> Self {
        let initial_hw = HardwareSnapshot {
            ram_used_mb: 0,
            ram_usable_mb: 14028,
            ram_avail_mb: 14028,
            pagefile_delta_mb: 0,
            raksaka_rss_kb: 0,
            ollama_rss_mb: 0,
            cpu_percent: 0.0,
            temp_celsius: None,
            temp_source: TempSource::LoadClockProxy,
            health_level: HealthLevel::Normal,
            tokens_per_sec: 0.0,
            ctx_used: 0,
            ctx_limit: 8192,
        };

        let bubbles = VecDeque::with_capacity(MAX_CHAT_BUBBLES);

        Self {
            active_tab: ActiveTab::Workspace,
            session_id: "default-session".to_string(),
            workspace_path,
            model_name: "raksaka-qwen3.5:9b".to_string(),
            model_vision_supported: true,
            needs_calibration: true,
            calibration_status: None,

            lifecycle: AgentLifecycleState::Idle,
            pace_mode: PaceMode::Fast,
            thinking_visible_global: false,

            bubbles,
            next_bubble_id: 1,
            chat_scroll_offset: 0,
            pending_approval: None,
            pending_image: None,
            toast_message: None,

            hardware: initial_hw,
            telemetry_history: VecDeque::with_capacity(MAX_TELEMETRY_SAMPLES),
            health_alert: None,
            logs: VecDeque::with_capacity(MAX_LOG_ENTRIES),
            skills: default_skills(),

            hit_targets: Vec::new(),
        }
    }

    pub fn push_bubble(&mut self, bubble: ChatBubble) {
        if self.bubbles.len() >= MAX_CHAT_BUBBLES {
            self.bubbles.pop_front();
        }
        self.bubbles.push_back(bubble);
        self.chat_scroll_offset = 0;
    }

    pub fn push_log(&mut self, entry: StructuredLogEntry) {
        if self.logs.len() >= MAX_LOG_ENTRIES {
            self.logs.pop_front();
        }
        self.logs.push_back(entry);
    }

    pub fn push_hardware(&mut self, snap: HardwareSnapshot) {
        self.hardware = snap.clone();
        if self.telemetry_history.len() >= MAX_TELEMETRY_SAMPLES {
            self.telemetry_history.pop_front();
        }
        self.telemetry_history.push_back(snap);
    }

    pub fn ensure_active_assistant_bubble(&mut self) -> &mut ChatBubble {
        let needs_new = !matches!(
            self.bubbles.back().map(|b| b.role),
            Some(BubbleRole::Assistant)
        );
        if needs_new {
            let id = self.next_bubble_id;
            self.next_bubble_id += 1;
            let b = ChatBubble::new_assistant(id, self.thinking_visible_global);
            self.push_bubble(b);
        }
        self.bubbles.back_mut().expect("bubble just pushed")
    }

    pub fn toggle_global_thinking(&mut self) {
        self.thinking_visible_global = !self.thinking_visible_global;
        let v = self.thinking_visible_global;
        for b in &mut self.bubbles {
            b.think_vis.set_global(v);
        }
    }

    pub fn toggle_message_thinking(&mut self, bubble_id: u64) {
        if let Some(b) = self.bubbles.iter_mut().find(|b| b.id == bubble_id) {
            b.think_vis.toggle_message();
        }
    }

    pub fn find_code_block(&self, bubble_id: u64, block_idx: usize) -> Option<&str> {
        let b = self.bubbles.iter().find(|b| b.id == bubble_id)?;
        match b.blocks.get(block_idx)? {
            BubbleBlock::CodeBox { raw_code, .. } => Some(raw_code.as_str()),
            _ => None,
        }
    }
}

fn default_skills() -> Vec<SkillUiEntry> {
    vec![
        SkillUiEntry { id: "web-client", description: "Tier-1 HTTP/xh & Tier-2 agent-browser", enabled: true, cli_available: true },
        SkillUiEntry { id: "structural-code", description: "ast-grep (sg) & Tree-sitter AST", enabled: true, cli_available: true },
        SkillUiEntry { id: "sec-audit", description: "Semgrep SAST & OWASP/CWE review", enabled: true, cli_available: true },
        SkillUiEntry { id: "live-docs", description: "context7 (ctx7) live library docs", enabled: true, cli_available: true },
        SkillUiEntry { id: "systematic-debug", description: "Root-cause debugging & Loop Breaker", enabled: true, cli_available: true },
        SkillUiEntry { id: "spec-verify", description: "Micro-spec planning & build proof", enabled: true, cli_available: true },
        SkillUiEntry { id: "visual-inspector", description: "Native Vision qwen3.5 analysis", enabled: true, cli_available: true },
        SkillUiEntry { id: "local-data", description: "duckdb / sqlite3 read-only query", enabled: true, cli_available: true },
        SkillUiEntry { id: "git-ops", description: "git / gh diff, commit & rollback", enabled: true, cli_available: true },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_virtualized_chat_caps_at_40_bubbles() {
        let mut state = AppState::new(PathBuf::from("."));
        for i in 0..60 {
            let id = state.next_bubble_id;
            state.next_bubble_id += 1;
            state.push_bubble(ChatBubble::new_user(id, format!("msg {i}"), None));
        }
        assert_eq!(state.bubbles.len(), MAX_CHAT_BUBBLES);
    }

    #[test]
    fn test_log_ring_buffer_caps_at_500() {
        let mut state = AppState::new(PathBuf::from("."));
        for i in 0..650 {
            state.push_log(StructuredLogEntry {
                timestamp: "2026-12-16 20:00:00".to_string(),
                level: "INFO".to_string(),
                tag: "SYS".to_string(),
                message: format!("log {i}"),
            });
        }
        assert_eq!(state.logs.len(), MAX_LOG_ENTRIES);
    }

    #[test]
    fn test_live_streaming_delta_formats_markdown_without_waiting_for_finish() {
        let mut bubble = ChatBubble::new_assistant(1, false);
        let long_md = "### Judul Live\n\nIni **teks tebal** dengan `inline_code` yang cukup panjang agar melewati buffer lookahead 64 byte.\n";
        bubble.apply_formatted_delta(FormattedDelta::PlainText(long_md.to_string()));

        assert!(
            bubble
                .blocks
                .iter()
                .any(|b| matches!(b, BubbleBlock::Heading(h) if h == "Judul Live")),
            "Heading should be emitted live during streaming"
        );
        bubble.finish_stream();
        assert!(bubble.blocks.iter().any(|b| matches!(
            b,
            BubbleBlock::PlainText(s) if s.contains("teks tebal") && !s.contains("**")
        )));
    }
}
