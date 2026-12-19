use std::collections::VecDeque;
use std::path::PathBuf;

use raksaka_core::events::{
    AgentLifecycleState, AuditStatus, FormattedDelta, HardwareSnapshot, HealthAlertPayload,
    HealthLevel, HeavyProcessEntry, LoadedSessionMessage, ModelRosterEntry, PaceMode,
    SessionRosterEntry, SkillAuditResult, SkillRuntimeStatus, StructuredLogEntry, TempSource,
    ToolApprovalCard,
};
use windows::Win32::Foundation::RECT;

use crate::formatter::{MdToPlainStreamFormatter, ThinkStreamInterceptor, ThinkVisibility};

pub const MAX_CHAT_BUBBLES: usize = 40;
pub const MAX_LOG_ENTRIES: usize = 500;
pub const MAX_TELEMETRY_SAMPLES: usize = 180;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Workspace,
    Training,
    Monitor,
    RulesSkills,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFilter {
    All,
    WarnAlert,
    Vision,
    Guard,
    Audit,
}

impl LogFilter {
    pub fn matches(&self, entry: &StructuredLogEntry) -> bool {
        match self {
            LogFilter::All => true,
            LogFilter::WarnAlert => matches!(entry.level.as_str(), "WARN" | "ALERT" | "ERROR"),
            LogFilter::Vision => entry.tag.eq_ignore_ascii_case("VISION"),
            LogFilter::Guard => entry.tag.eq_ignore_ascii_case("GUARD"),
            LogFilter::Audit => entry.tag.eq_ignore_ascii_case("AUDIT"),
        }
    }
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
    ToolPill {
        tool_name: String,
        summary: String,
        success: bool,
    },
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

    pub fn from_loaded_message(
        id: u64,
        msg: &LoadedSessionMessage,
        global_think_visible: bool,
    ) -> Self {
        let role = match msg.role.as_str() {
            "user" => BubbleRole::User,
            "assistant" => BubbleRole::Assistant,
            _ => BubbleRole::SystemNotice,
        };
        let mut bubble = Self {
            id,
            role,
            think: ThinkStreamInterceptor::new(),
            think_vis: ThinkVisibility::new(global_think_visible),
            blocks: Vec::new(),
            audit_result: None,
            image_attachment: None,
            formatter: MdToPlainStreamFormatter::new(),
        };
        if !msg.thinking_content.is_empty() {
            bubble.think.feed_thinking(
                &msg.thinking_content,
                Some(msg.thinking_duration_ms),
                Some(msg.thinking_tokens),
            );
        }
        if role == BubbleRole::Assistant {
            bubble.apply_formatted_delta(FormattedDelta::PlainText(msg.raw_content.clone()));
            bubble.finish_stream();
        } else {
            bubble.blocks.push(BubbleBlock::PlainText(msg.raw_content.clone()));
        }
        let status = match msg.audit_status.as_str() {
            "verified" => Some(AuditStatus::Verified),
            "mismatch" => Some(AuditStatus::Mismatch),
            "missing_header" => Some(AuditStatus::MissingHeader),
            _ => None,
        };
        if let Some(st) = status {
            let split_csv = |s: &str| -> Vec<String> {
                s.split(',')
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .map(str::to_string)
                    .collect()
            };
            bubble.audit_result = Some(SkillAuditResult {
                reported_by_llm: split_csv(&msg.reported_skills),
                actual_by_engine: split_csv(&msg.actual_skills),
                status: st,
            });
        }
        bubble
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

    pub fn push_tool_activity(&mut self, tool_name: String, summary: String, success: bool) {
        self.blocks.push(BubbleBlock::ToolPill {
            tool_name,
            summary,
            success,
        });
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitAction {
    SelectTab(ActiveTab),
    PickWorkspaceFolder,
    CompleteOnboarding,
    EditUserProfile,
    CopyOllamaEnv,
    SetLogFilter(LogFilter),
    ClearLogs,
    QuickPrompt(&'static str),
    ToggleThinkingGlobal,
    ToggleThinkingEnabled,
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
    RepairMissingClis,
    InstallGithubSkill,
    InstallGithubPreset(&'static str),
    ApplyOllamaEnvOptimization,
    ToggleModelPicker,
    RefreshModels,
    SelectModel(usize),
    SelectTrainingTarget(usize),
    StartTraining,
    CancelTraining,
    RefreshProcesses,
    CloseProcessSafe(u32),
    ForceKillProcess { pid: u32, name: String },
    ToggleSessionPanel,
    NewSession,
    LoadSession(String),
    DeleteSession { id: String, title: String, size_bytes: u64 },
    OpenSessionsFolder,
}

#[derive(Debug, Clone)]
pub struct HitTarget {
    pub rect: RECT,
    pub action: HitAction,
}

pub struct AppState {
    pub active_tab: ActiveTab,
    pub session_id: String,
    pub user_name: String,
    pub workspace_path: PathBuf,
    pub base_model: String,
    pub model_name: String,
    pub model_vision_supported: bool,

    pub onboarding_required: bool,
    pub editing_profile: bool,
    pub needs_calibration: bool,
    pub calibrating_active: bool,
    pub cli_repair_active: bool,
    pub models_scanning: bool,
    pub calibration_status: Option<String>,
    pub calibration_failed: bool,

    pub lifecycle: AgentLifecycleState,
    pub processing_stage_label: String,
    pub pace_mode: PaceMode,
    pub thinking_visible_global: bool,
    pub thinking_enabled: bool,
    pub anim_frame: u8,

    pub bubbles: VecDeque<ChatBubble>,
    pub next_bubble_id: u64,
    pub chat_scroll_offset: i32,
    pub chat_max_scroll: std::cell::Cell<i32>,
    pub chat_auto_scroll: bool,
    pub pending_approval: Option<ToolApprovalCard>,
    pub pending_image: Option<PathBuf>,
    pub toast_message: Option<String>,
    pub toast_level: String,

    pub hardware: HardwareSnapshot,
    pub telemetry_history: VecDeque<HardwareSnapshot>,
    pub health_alert: Option<HealthAlertPayload>,
    pub logs: VecDeque<StructuredLogEntry>,
    pub log_filter: LogFilter,
    pub skills: Vec<SkillRuntimeStatus>,
    pub skills_scroll_offset: i32,
    pub skills_max_scroll: std::cell::Cell<i32>,
    pub github_skill_installing: bool,
    pub github_skill_status: Option<(bool, String)>,

    pub discovered_models: Vec<ModelRosterEntry>,
    pub active_provider: String,
    pub active_is_trained: bool,
    pub active_providers: Vec<String>,
    pub model_picker_open: bool,

    pub training_target_idx: usize,
    pub training_in_progress: bool,
    pub training_percent: u8,
    pub training_stage: String,
    pub training_anim_frame: u8,
    pub training_logs: VecDeque<String>,

    pub heavy_processes: Vec<HeavyProcessEntry>,
    pub process_advisor_recommendation: String,

    pub sessions: Vec<SessionRosterEntry>,
    pub total_sessions_size_bytes: u64,
    pub session_panel_open: bool,

    pub opt_tier: String,
    pub opt_kv_quant: String,
    pub opt_num_ctx: u32,
    pub opt_num_keep: u32,
    pub opt_num_thread: u32,
    pub opt_num_batch: u32,
    pub opt_keep_alive: String,
    pub opt_env_optimized: bool,

    /// Layered hit targets: chat_hits (lower priority) vs chrome_hits (header/toolbar/composer).
    pub chat_hit_targets: Vec<HitTarget>,
    pub chrome_hit_targets: Vec<HitTarget>,
    pub hovered_action: Option<HitAction>,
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
            is_llm_busy: false,
            baseline_ram_mb: 0,
        };

        Self {
            active_tab: ActiveTab::Workspace,
            session_id: "default-session".to_string(),
            user_name: "User".to_string(),
            workspace_path,
            base_model: "Memindai model...".to_string(),
            model_name: "Memindai model...".to_string(),
            model_vision_supported: true,

            onboarding_required: false,
            editing_profile: false,
            needs_calibration: true,
            calibrating_active: false,
            cli_repair_active: false,
            models_scanning: false,
            calibration_status: None,
            calibration_failed: false,

            lifecycle: AgentLifecycleState::Idle,
            processing_stage_label: String::new(),
            pace_mode: PaceMode::Fast,
            thinking_visible_global: false,
            thinking_enabled: false,
            anim_frame: 0,

            bubbles: VecDeque::with_capacity(MAX_CHAT_BUBBLES),
            next_bubble_id: 1,
            chat_scroll_offset: 0,
            chat_max_scroll: std::cell::Cell::new(0),
            chat_auto_scroll: true,
            pending_approval: None,
            pending_image: None,
            toast_message: None,
            toast_level: "INFO".to_string(),

            hardware: initial_hw,
            telemetry_history: VecDeque::with_capacity(MAX_TELEMETRY_SAMPLES),
            health_alert: None,
            logs: VecDeque::with_capacity(MAX_LOG_ENTRIES),
            log_filter: LogFilter::All,
            skills: raksaka_skills::load_all_skills()
                .into_iter()
                .map(|m| {
                    let domain = m
                        .when_block
                        .lines()
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_start_matches('-')
                        .trim()
                        .to_string();
                    SkillRuntimeStatus {
                        id: m.id,
                        enabled: true,
                        cli_available: true,
                        status_label: "Ready".to_string(),
                        domain,
                        install_hint: String::new(),
                    }
                })
                .collect(),
            skills_scroll_offset: 0,
            skills_max_scroll: std::cell::Cell::new(0),
            github_skill_installing: false,
            github_skill_status: None,

            discovered_models: Vec::new(),
            active_provider: "Ollama".to_string(),
            active_is_trained: false,
            active_providers: Vec::new(),
            model_picker_open: false,

            training_target_idx: 0,
            training_in_progress: false,
            training_percent: 0,
            training_stage: "Siap Training".to_string(),
            training_anim_frame: 0,
            training_logs: VecDeque::with_capacity(120),

            heavy_processes: Vec::new(),
            process_advisor_recommendation: "Klik [Scan Proses] untuk memeriksa aplikasi pemakan RAM.".to_string(),

            sessions: Vec::new(),
            total_sessions_size_bytes: 0,
            session_panel_open: false,

            opt_tier: "Mid".to_string(),
            opt_kv_quant: "q8_0".to_string(),
            opt_num_ctx: 8192,
            opt_num_keep: 420,
            opt_num_thread: 6,
            opt_num_batch: 512,
            opt_keep_alive: "15m".to_string(),
            opt_env_optimized: false,

            chat_hit_targets: Vec::new(),
            chrome_hit_targets: Vec::new(),
            hovered_action: None,
        }
    }

    pub fn push_bubble(&mut self, bubble: ChatBubble) {
        if self.bubbles.len() >= MAX_CHAT_BUBBLES {
            self.bubbles.pop_front();
        }
        self.bubbles.push_back(bubble);
        self.chat_auto_scroll = true;
    }

    pub fn push_log(&mut self, entry: StructuredLogEntry) {
        if self.logs.len() >= MAX_LOG_ENTRIES {
            self.logs.pop_front();
        }
        self.logs.push_back(entry);
    }

    pub fn push_training_log(&mut self, line: String) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.training_logs.len() >= 120 {
            self.training_logs.pop_front();
        }
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() % 86400)
            .unwrap_or(0);
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        self.training_logs.push_back(format!("[{h:02}:{m:02}:{s:02}] {trimmed}"));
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

    pub fn any_async_active(&self) -> bool {
        self.training_in_progress
            || self.calibrating_active
            || self.cli_repair_active
            || self.models_scanning
            || !matches!(
                self.lifecycle,
                AgentLifecycleState::Idle | AgentLifecycleState::PausedForBreak
            )
    }

    pub fn spinner_char(&self) -> char {
        const FRAMES: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
        FRAMES[(self.anim_frame as usize) % FRAMES.len()]
    }

    pub fn dots(&self) -> &'static str {
        match self.anim_frame % 4 {
            0 => "",
            1 => ".",
            2 => "..",
            _ => "...",
        }
    }

    pub fn apply_models_discovered(
        &mut self,
        models: Vec<ModelRosterEntry>,
        active_model: String,
        active_provider: String,
        active_is_trained: bool,
        active_providers: Vec<String>,
    ) {
        self.base_model = active_model.clone();
        let matched = models
            .iter()
            .find(|m| m.id == active_model && m.provider == active_provider);
        self.model_vision_supported = matched
            .and_then(|m| m.supports_vision)
            .unwrap_or(true);
        self.model_name = matched
            .filter(|m| !m.calibrated_model_name.is_empty())
            .map(|m| m.calibrated_model_name.clone())
            .unwrap_or(active_model);
        self.discovered_models = models;
        self.active_provider = active_provider;
        self.active_is_trained = active_is_trained;
        self.active_providers = active_providers;
        self.needs_calibration = !active_is_trained;
        if self.training_target_idx >= self.discovered_models.len() {
            self.training_target_idx = 0;
        }
    }

    pub fn hit_test(&self, x: i32, y: i32) -> Option<HitAction> {
        let contains = |r: &RECT| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
        // Chrome (header, toolbar, composer, onboarding, home banner) ALWAYS has higher priority
        if let Some(t) = self.chrome_hit_targets.iter().rev().find(|t| contains(&t.rect)) {
            return Some(t.action.clone());
        }
        self.chat_hit_targets
            .iter()
            .rev()
            .find(|t| contains(&t.rect))
            .map(|t| t.action.clone())
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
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

    #[test]
    fn test_chrome_hit_targets_win_over_chat_hit_targets() {
        let mut state = AppState::new(PathBuf::from("."));
        state.chat_hit_targets.push(HitTarget {
            rect: RECT { left: 0, top: 0, right: 200, bottom: 100 },
            action: HitAction::ToggleThinkingMessage(1),
        });
        state.chrome_hit_targets.push(HitTarget {
            rect: RECT { left: 10, top: 10, right: 100, bottom: 40 },
            action: HitAction::PauseBreak,
        });
        assert!(matches!(state.hit_test(50, 20), Some(HitAction::PauseBreak)));
    }

    #[test]
    fn test_models_discovered_syncs_base_and_calibrated_model_name() {
        let mut state = AppState::new(PathBuf::from("."));
        state.apply_models_discovered(
            vec![ModelRosterEntry {
                id: "huihui_ai/gemma-4-abliterated:12b".to_string(),
                provider: "ollama".to_string(),
                endpoint: "http://localhost:11434".to_string(),
                size_gb: Some(7.0),
                ram_fit: "Optimal".to_string(),
                supports_vision: Some(true),
                is_trained: false,
                is_stale: false,
                calibrated_model_name: "raksaka-gemma-4-abliterated:12b".to_string(),
            }],
            "huihui_ai/gemma-4-abliterated:12b".to_string(),
            "ollama".to_string(),
            false,
            vec!["ollama".to_string()],
        );
        assert_eq!(state.base_model, "huihui_ai/gemma-4-abliterated:12b");
        assert_eq!(state.model_name, "raksaka-gemma-4-abliterated:12b");
        assert!(state.needs_calibration);
    }

    #[test]
    fn test_pause_for_break_flushes_trailing_stream_buffer() {
        let mut bubble = ChatBubble::new_assistant(1, false);
        bubble.apply_formatted_delta(FormattedDelta::PlainText("Teks pendek terakhir".to_string()));
        // Held in 64-byte lookahead until finish_stream() (called on Idle or PausedForBreak)
        assert!(bubble.blocks.is_empty());
        bubble.finish_stream();
        assert!(matches!(
            bubble.blocks.as_slice(),
            [BubbleBlock::PlainText(s)] if s == "Teks pendek terakhir"
        ));
    }
}
