// crates/raksaka-core/src/events.rs

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaceMode {
    Fast,
    Deep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditStatus {
    Verified,
    Mismatch,
    MissingHeader,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TempSource {
    WmiAcpi,
    LibreHardwareMonitor,
    LoadClockProxy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthLevel {
    Normal,
    Advisory,
    BreakRecommended,
}

#[derive(Debug, Clone)]
pub struct HealthAlertPayload {
    pub level: HealthLevel,
    pub title: String,
    pub message: String,
    pub recommend_pause: bool,
}

#[derive(Debug, Clone)]
pub struct ToolApprovalCard {
    pub call_id: String,
    pub tool_name: String,
    pub summary: String,
    pub command_or_diff: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct StructuredLogEntry {
    pub timestamp: String,
    pub level: String,
    pub tag: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct SkillRuntimeStatus {
    pub id: String,
    pub enabled: bool,
    pub cli_available: bool,
    pub status_label: String,
    pub domain: String,
    pub install_hint: String,
}

#[derive(Debug, Clone)]
pub struct ModelRosterEntry {
    pub id: String,
    pub provider: String,
    pub endpoint: String,
    pub size_gb: Option<f32>,
    pub ram_fit: String,
    pub supports_vision: Option<bool>,
    pub is_trained: bool,
    pub is_stale: bool,
    pub calibrated_model_name: String,
}

#[derive(Debug, Clone)]
pub struct HeavyProcessEntry {
    pub pid: u32,
    pub name: String,
    pub rss_mb: u64,
    pub is_pinned_llm: bool,
}

#[derive(Debug, Clone)]
pub struct SessionRosterEntry {
    pub id: String,
    pub title: String,
    pub workspace_path: String,
    pub message_count: usize,
    pub size_bytes: u64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct LoadedSessionMessage {
    pub role: String,
    pub raw_content: String,
    pub thinking_content: String,
    pub thinking_duration_ms: u64,
    pub thinking_tokens: u32,
    pub reported_skills: String,
    pub actual_skills: String,
    pub audit_status: String,
}

#[derive(Debug, Clone)]
pub enum UiCommand {
    SendPrompt {
        session_id: String,
        text: String,
        image_path: Option<std::path::PathBuf>,
    },
    PauseForBreak {
        unload_model_immediately: bool,
    },
    ResumeFromCheckpoint {
        session_id: String,
        force_ignore_thermal_warning: bool,
    },
    UnloadModelNow, // keep_alive = 0 + agent-browser close
    UndoLastTurn {
        session_id: String,
    },
    ApproveTool {
        call_id: String,
        approved: bool,
    },
    RunOneClickCalibration {
        base_model: String,
    },
    SetThinkingVisible(bool),
    SetThinkingEnabled(bool),
    SetPaceMode(PaceMode), // Fast | Deep
    ToggleSkill {
        skill_id: String,
        enabled: bool,
    },
    SwitchWorkspace(std::path::PathBuf),
    CompleteOnboarding {
        user_name: String,
        workspace_path: std::path::PathBuf,
    },
    UpdateUserProfile {
        user_name: String,
        base_model: String,
    },
    ReprobeSkills,
    RepairMissingClis,
    RefreshModels {
        custom_endpoint: Option<String>,
    },
    SelectModel {
        base_model: String,
        provider: String,
        endpoint: String,
    },
    StartModelTraining {
        base_model: String,
        provider: String,
        endpoint: String,
    },
    CancelModelTraining,
    RefreshProcessAdvisor,
    CloseProcessSafe {
        pid: u32,
    },
    ForceKillProcess {
        pid: u32,
    },
    NewSession,
    LoadSession {
        session_id: String,
    },
    DeleteSession {
        session_id: String,
    },
    RefreshSessions,
    ApplyOllamaEnvOptimization {
        kv_cache_type: Option<String>,
    },
    InstallGithubSkill {
        repo_or_url: String,
    },
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    LifecycleChanged(AgentLifecycleState),
    HardwareTick(HardwareSnapshot),
    HealthAlert(HealthAlertPayload),
    ThinkingDelta {
        elapsed_ms: u64,
        token_count: u32,
        delta: String,
    },
    FormattedStreamDelta(FormattedDelta), // Sudah dikonversi bersih dari Markdown ke Plaintext!
    SkillAuditVerified(SkillAuditResult),
    ToolApprovalRequested(ToolApprovalCard),
    VisionRejected {
        model: String,
        filename: String,
        reason: String,
    },
    CalibrationProgress {
        step: u8,
        total: u8,
        message: String,
        done: bool,
        success: bool,
    },
    LogAppended(StructuredLogEntry),
    OnboardingRequired {
        default_workspace: std::path::PathBuf,
    },
    ProfileLoaded {
        user_name: String,
        workspace_path: std::path::PathBuf,
        base_model: String,
        calibrated_model: String,
        needs_calibration: bool,
    },
    SkillStatusesUpdated(Vec<SkillRuntimeStatus>),
    ToastNotice {
        level: String,
        message: String,
    },
    ToolActivity {
        tool_name: String,
        summary: String,
        success: bool,
    },
    ModelsDiscovered {
        models: Vec<ModelRosterEntry>,
        active_model: String,
        active_provider: String,
        active_is_trained: bool,
        active_providers: Vec<String>,
    },
    TrainingProgress {
        base_model: String,
        percent: u8,
        stage: String,
        log_line: String,
        finished: bool,
        success: bool,
    },
    ProcessAdvisorUpdated {
        processes: Vec<HeavyProcessEntry>,
        ram_avail_mb: u64,
        ram_usable_mb: u64,
        recommendation: String,
    },
    ThinkingEnabledChanged(bool),
    SessionsUpdated {
        sessions: Vec<SessionRosterEntry>,
        active_session_id: String,
        total_size_bytes: u64,
    },
    SessionLoaded {
        session_id: String,
        messages: Vec<LoadedSessionMessage>,
    },
    ProcessingStage {
        block: u8,
        total_blocks: u8,
        label: String,
    },
    OptimizationTelemetry {
        tier: String,
        kv_quant: String,
        num_ctx: u32,
        num_keep: u32,
        num_thread: u32,
        num_batch: u32,
        keep_alive: String,
        env_optimized: bool,
    },
    GithubSkillInstallResult {
        ok: bool,
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentLifecycleState {
    Idle,
    RoutingSkills,
    LoadingModel,
    StreamingThinking,
    StreamingAnswer,
    ExecutingTool,
    AwaitingApproval,
    PausePending, // Menunggu atomic disk write (5-20ms) selesai sebelum PAUSED!
    PausedForBreak,
    Resuming,
}

#[derive(Debug, Clone)]
pub enum FormattedDelta {
    PlainText(String),
    Heading(String),
    BulletItem(String),
    CodeBlockStart { lang: String },
    CodeBlockLine(String),
    CodeBlockEnd { full_raw_code: String },
}

#[derive(Debug, Clone)]
pub struct SkillAuditResult {
    pub reported_by_llm: Vec<String>,
    pub actual_by_engine: Vec<String>,
    pub status: AuditStatus, // Verified | Mismatch | MissingHeader
}

#[derive(Debug, Clone)]
pub struct HardwareSnapshot {
    pub ram_used_mb: u64,
    pub ram_usable_mb: u64, // ~14028 MB (13.7 GB) pada Advan Workplus
    pub ram_avail_mb: u64,
    pub pagefile_delta_mb: i64,
    pub raksaka_rss_kb: u64, // Self-audit target <= 15360 KB (15 MB)
    pub ollama_rss_mb: u64,
    pub cpu_percent: f32,
    pub temp_celsius: Option<f32>,
    pub temp_source: TempSource, // WmiAcpi | LibreHardwareMonitor | LoadClockProxy
    pub health_level: HealthLevel, // Normal | Advisory | BreakRecommended
    pub tokens_per_sec: f32,
    pub ctx_used: u32,
    pub ctx_limit: u32,
    pub is_llm_busy: bool,
    pub baseline_ram_mb: u64,
}
