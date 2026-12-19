use crate::budgeter::{
    compact_old_tool_outputs, estimate_messages_tokens, ContextBudgeter, PromptMessage, PromptRole,
};
use crate::events::{
    AgentLifecycleState, AuditStatus, EngineEvent, FormattedDelta, HardwareSnapshot,
    HealthAlertPayload, HealthLevel, HeavyProcessEntry, LoadedSessionMessage, ModelRosterEntry,
    PaceMode, SessionRosterEntry, SkillRuntimeStatus, StructuredLogEntry, ToolApprovalCard,
    UiCommand,
};
use crate::lifecycle::{IdempotencyGuard, LifecycleMachine, LoopBreaker};
use crate::skill_audit::SkillAuditVerifier;
use raksaka_guard::{
    close_process_gracefully, force_terminate_process, physical_core_count, reap_agent_browser,
    scan_heavy_user_processes, HealthLevel as GuardHealthLevel, HysteresisEngine, HysteresisInput,
    TempSource as GuardTempSource, ThermalSensor, WinTelemetrySampler,
};
use raksaka_llm::{
    apply_ollama_env_optimization, build_model_profile_with_cores, chat_stream_openai_compat,
    compute_optimal_num_ctx, discover_local_models, estimate_ram_fit, extract_tool_call_blocks,
    parse_kv_architecture, prepare_image_from_path, repair_tool_json, ChatMessage, ChatOptions,
    ChatRequest, DiscoveryReport, EnvChecker, KvArchitecture, LocalProvider, OllamaClient,
    OllamaToolCall, OllamaToolFunction, RamFitLevel, VisionCapabilityCache,
};
use raksaka_memory::{
    now_unix_secs, CalibratedModelRecord, ExecutedToolRecord as DbExecutedToolRecord, MemoryStore,
    SessionCheckpoint, StoredMessage,
};
use raksaka_skills::{
    calibrate_brain, calibrated_model_slug, compute_rules_sha256, install_skill_from_github,
    load_all_skills, load_builtin_core_prompt, load_skills_from_dir, probe_all_clis,
    probe_skills_availability, repair_missing_clis, run_training_pipeline, CalibrationConfig,
    ProCalibrationProfile, SkillManifest, SkillRouter, DEFAULT_BAKED_MODEL, DEFAULT_BASE_MODEL,
};
use raksaka_tools::code_reader::{format_outline, list_dir, outline_file, read_range};
use raksaka_tools::dep_audit::run_dependency_audit;
use raksaka_tools::fs_atomic::{apply_patch_atomic, undo_last_turn_db, MemoryUndoAdapter};
use raksaka_tools::live_docs::fetch_live_docs;
use raksaka_tools::mem_graph::query_memory_graph;
use raksaka_tools::perf_check::run_perf_check;
use raksaka_tools::safety_gate::{RiskClassifier, RiskLevel, ToolRiskInput};
use raksaka_tools::search::{search_code, SearchOptions};
use raksaka_tools::sec_scanner::scan_workspace_security;
use raksaka_tools::shell_exec::run_guarded_command;
use raksaka_tools::test_runner::run_project_tests;
use raksaka_tools::web_tier1::WebTier1Client;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub struct AgentConfig {
    pub workspace_root: PathBuf,
    pub skills_dir: PathBuf,
    pub rules_path: PathBuf,
    pub model_name: String,
    pub base_model: String,
    pub ollama_base_url: String,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            workspace_root: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            skills_dir: PathBuf::from("skills"),
            rules_path: PathBuf::from("rules/builtin_core.md"),
            model_name: DEFAULT_BAKED_MODEL.to_string(),
            base_model: DEFAULT_BASE_MODEL.to_string(),
            ollama_base_url: "http://localhost:11434".to_string(),
        }
    }
}

pub struct ActiveTurnState {
    pub session_id: String,
    pub turn_id: i64,
    pub cancel: CancellationToken,
    pub partial_thinking: String,
    pub partial_response: String,
    pub active_skills: Vec<String>,
    pub idempotency: IdempotencyGuard,
    pub loop_breaker: LoopBreaker,
}

/// Lock-free metrics shared between inference loop and the independent 1-second telemetry task.
#[derive(Default)]
struct LiveInferenceMetrics {
    tokens_per_sec_x100: AtomicU64,
    ctx_used: AtomicU32,
    ctx_limit: AtomicU32,
    is_llm_busy: AtomicBool,
    baseline_ram_mb: AtomicU64,
}

/// Core orchestrator wiring LLM, Skills, Guard, Memory, and Tools over `UiCommand` <-> `EngineEvent`.
pub struct AgentEngine {
    config: AgentConfig,
    user_name: String,
    active_provider: LocalProvider,
    active_endpoint: String,
    active_is_trained: bool,
    active_supports_vision: bool,
    active_kv_arch: Option<KvArchitecture>,
    last_discovery: DiscoveryReport,
    memory: Arc<MemoryStore>,
    llm: OllamaClient,
    vision_cache: VisionCapabilityCache,
    manifests: Vec<SkillManifest>,
    router: SkillRouter,
    availability: HashMap<String, bool>,
    disabled_skills: HashSet<String>,
    safety_gate: RiskClassifier,
    web_client: WebTier1Client,
    lifecycle: LifecycleMachine,
    budgeter: ContextBudgeter,
    pace_mode: PaceMode,
    thinking_visible: bool,
    thinking_enabled: bool,
    active_session_id: String,
    live_metrics: Arc<LiveInferenceMetrics>,
    last_ram_avail_mb: u64,
    usable_ram_mb: u64,
    active_turn: Option<ActiveTurnState>,
    turn_counter: i64,
    event_tx: mpsc::Sender<EngineEvent>,
}

impl AgentEngine {
    pub fn new(
        config: AgentConfig,
        memory: Arc<MemoryStore>,
        event_tx: mpsc::Sender<EngineEvent>,
    ) -> Result<Self, String> {
        let llm = OllamaClient::new(&config.ollama_base_url).map_err(|e| e.to_string())?;
        let mut manifests = load_all_skills();
        if config.skills_dir.exists() {
            for disk_skill in load_skills_from_dir(&config.skills_dir).unwrap_or_default() {
                if !manifests.iter().any(|m| m.id == disk_skill.id) {
                    manifests.push(disk_skill);
                }
            }
        }
        let cli_report = probe_all_clis();
        let (availability, _) = probe_skills_availability(&manifests, &cli_report, false);
        let router = SkillRouter::new(manifests.clone());
        let safety_gate = RiskClassifier::new(Some(config.workspace_root.clone()));
        let active_endpoint = config.ollama_base_url.clone();

        Ok(Self {
            config,
            user_name: "User".to_string(),
            active_provider: LocalProvider::Ollama,
            active_endpoint,
            active_is_trained: false,
            active_supports_vision: false,
            active_kv_arch: None,
            last_discovery: DiscoveryReport::default(),
            memory,
            llm,
            vision_cache: VisionCapabilityCache::new(),
            manifests,
            router,
            availability,
            disabled_skills: HashSet::new(),
            safety_gate,
            web_client: WebTier1Client::new(),
            lifecycle: LifecycleMachine::new(),
            budgeter: ContextBudgeter::default(),
            pace_mode: PaceMode::Fast,
            thinking_visible: false,
            thinking_enabled: false,
            active_session_id: format!("session-{}", now_unix_secs()),
            live_metrics: Arc::new(LiveInferenceMetrics::default()),
            last_ram_avail_mb: 8192,
            usable_ram_mb: 14028,
            active_turn: None,
            turn_counter: 0,
            event_tx,
        })
    }

    /// Run the main command loop alongside an independent 1-second hardware telemetry task.
    pub async fn run(mut self, mut cmd_rx: mpsc::Receiver<UiCommand>) {
        let mut init_telemetry = WinTelemetrySampler::new();
        let initial_mem = init_telemetry.sample_memory();
        self.last_ram_avail_mb = initial_mem.ram_avail_mb;
        if initial_mem.ram_usable_mb > 0 {
            self.usable_ram_mb = initial_mem.ram_usable_mb;
        }
        self.live_metrics
            .baseline_ram_mb
            .store(initial_mem.ram_used_mb, Ordering::Relaxed);
        self.live_metrics
            .ctx_limit
            .store(self.budgeter.num_ctx, Ordering::Relaxed);

        // Spawn independent 1-second telemetry task so HardwareTick keeps updating even during inference/training.
        let telemetry_cancel = CancellationToken::new();
        let cancel_bg = telemetry_cancel.clone();
        let tx_bg = self.event_tx.clone();
        let metrics_bg = Arc::clone(&self.live_metrics);
        tokio::spawn(async move {
            let mut telemetry = WinTelemetrySampler::new();
            let thermal = ThermalSensor::new();
            let mut hysteresis = HysteresisEngine::new();
            let mut last_health = HealthLevel::Normal;
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            loop {
                tokio::select! {
                    _ = cancel_bg.cancelled() => break,
                    _ = tick.tick() => {
                        let mem = telemetry.sample_memory();
                        let cpu = telemetry.sample_cpu_and_clock();
                        let th = thermal.sample(&cpu);
                        let guard_lvl = hysteresis.update(
                            &HysteresisInput {
                                temp_celsius: th.temp_celsius,
                                throttling_detected: th.throttling_detected,
                                ram_avail_mb: mem.ram_avail_mb,
                                pagefile_delta_mb: mem.pagefile_delta_mb,
                            },
                            Instant::now(),
                        );
                        let health_level = map_health_level(guard_lvl);
                        let is_busy = metrics_bg.is_llm_busy.load(Ordering::Relaxed);
                        if !is_busy {
                            metrics_bg
                                .baseline_ram_mb
                                .store(mem.ram_used_mb, Ordering::Relaxed);
                        }
                        let tps = metrics_bg.tokens_per_sec_x100.load(Ordering::Relaxed) as f32 / 100.0;
                        let ctx_used = metrics_bg.ctx_used.load(Ordering::Relaxed);
                        let ctx_limit = metrics_bg.ctx_limit.load(Ordering::Relaxed);
                        let baseline_ram_mb = metrics_bg.baseline_ram_mb.load(Ordering::Relaxed);

                        let snap = HardwareSnapshot {
                            ram_used_mb: mem.ram_used_mb,
                            ram_usable_mb: mem.ram_usable_mb,
                            ram_avail_mb: mem.ram_avail_mb,
                            pagefile_delta_mb: mem.pagefile_delta_mb,
                            raksaka_rss_kb: mem.raksaka_rss_kb,
                            ollama_rss_mb: mem.ollama_rss_mb,
                            cpu_percent: cpu.cpu_percent,
                            temp_celsius: th.temp_celsius,
                            temp_source: map_temp_source(th.source),
                            health_level,
                            tokens_per_sec: tps,
                            ctx_used,
                            ctx_limit,
                            is_llm_busy: is_busy,
                            baseline_ram_mb,
                        };
                        let _ = tx_bg.try_send(EngineEvent::HardwareTick(snap));

                        if health_level != last_health {
                            last_health = health_level;
                            if health_level != HealthLevel::Normal {
                                let _ = tx_bg.try_send(EngineEvent::HealthAlert(HealthAlertPayload {
                                    level: health_level,
                                    title: if health_level == HealthLevel::BreakRecommended {
                                        "Break Recommended".to_string()
                                    } else {
                                        "Hardware Advisory".to_string()
                                    },
                                    message: format!(
                                        "RAM avail {} MB, temp {:?}°C",
                                        mem.ram_avail_mb, th.temp_celsius
                                    ),
                                    recommend_pause: health_level == HealthLevel::BreakRecommended,
                                }));
                            }
                        }
                    }
                }
            }
        });

        self.emit_startup_state().await;

        while let Some(command) = cmd_rx.recv().await {
            self.handle_command(command, &mut cmd_rx).await;
        }
        telemetry_cancel.cancel();
    }

    async fn emit_startup_state(&mut self) {
        if let Ok(Some(ws)) = self.memory.get_setting("workspace_path") {
            let p = PathBuf::from(&ws);
            if p.exists() {
                self.config.workspace_root = p.clone();
                self.safety_gate = RiskClassifier::new(Some(p));
            }
        }
        if let Ok(Some(name)) = self.memory.get_user_name() {
            if !name.trim().is_empty() {
                self.user_name = name;
            }
        }
        if let Ok(Some(base)) = self.memory.get_setting("base_model") {
            if !base.trim().is_empty() {
                self.config.base_model = base;
            }
        }
        if let Ok(Some(prov)) = self.memory.get_setting("active_provider") {
            self.active_provider = parse_provider(&prov);
        }
        if let Ok(Some(ep)) = self.memory.get_setting("active_endpoint") {
            if !ep.trim().is_empty() {
                self.active_endpoint = ep;
            }
        }
        if let Ok(Some(th)) = self.memory.get_setting("thinking_enabled") {
            self.thinking_enabled = th == "true" || th == "1";
        }
        let _ = self
            .event_tx
            .send(EngineEvent::ThinkingEnabledChanged(self.thinking_enabled))
            .await;

        let statuses = self.build_skill_statuses();
        let _ = self
            .event_tx
            .send(EngineEvent::SkillStatusesUpdated(statuses))
            .await;

        self.emit_sessions_updated().await;
        self.refresh_models_and_emit(None).await;
        self.emit_process_advisor().await;

        let onboarded = self.memory.is_onboarding_completed().unwrap_or(false);
        if !onboarded {
            let _ = self
                .event_tx
                .send(EngineEvent::OnboardingRequired {
                    default_workspace: self.config.workspace_root.clone(),
                })
                .await;
        } else {
            let _ = self
                .event_tx
                .send(EngineEvent::ProfileLoaded {
                    user_name: self.user_name.clone(),
                    workspace_path: self.config.workspace_root.clone(),
                    base_model: self.config.base_model.clone(),
                    calibrated_model: self.config.model_name.clone(),
                    needs_calibration: !self.active_is_trained,
                })
                .await;
        }
    }

    async fn refresh_models_and_emit(&mut self, custom_endpoint: Option<&str>) {
        let report = discover_local_models(custom_endpoint).await;
        self.last_discovery = report;

        // Auto-select first discovered model if the current/default base_model isn't installed
        let current_exists = self
            .last_discovery
            .models
            .iter()
            .any(|m| m.id == self.config.base_model && m.provider == self.active_provider);
        if !current_exists {
            if let Some(first) = self.last_discovery.models.first() {
                self.config.base_model = first.id.clone();
                self.active_provider = first.provider;
                self.active_endpoint = first.endpoint.clone();
            }
        }

        self.emit_models_roster().await;
    }

    fn resolve_calibrated_model_name(&self, base_model: &str, provider: LocalProvider) -> String {
        if let Ok(Some(rec)) = self
            .memory
            .get_calibrated_model(base_model, provider.as_str())
        {
            if !rec.calibrated_model_name.trim().is_empty() {
                return rec.calibrated_model_name;
            }
        }
        if provider == LocalProvider::Ollama {
            calibrated_model_slug(base_model)
        } else {
            base_model.to_string()
        }
    }

    async fn emit_models_roster(&mut self) {
        let rules_tpl = load_builtin_core_prompt(Some(&self.config.rules_path))
            .unwrap_or_else(|_| CalibrationConfig::default().system_prompt);
        let rules_sha = compute_rules_sha256(&self.user_name, &rules_tpl);

        let mut roster = Vec::with_capacity(self.last_discovery.models.len());
        let mut active_trained = false;
        let mut active_calibrated_name =
            self.resolve_calibrated_model_name(&self.config.base_model, self.active_provider);

        for m in &self.last_discovery.models {
            let prov_str = m.provider.as_str();
            let calibrated_name = self.resolve_calibrated_model_name(&m.id, m.provider);

            let db_rec = self
                .memory
                .get_calibrated_model(&m.id, prov_str)
                .ok()
                .flatten();
            let db_match = self
                .memory
                .is_model_calibrated(&m.id, prov_str, &rules_sha, &self.user_name)
                .unwrap_or(false);
            let is_trained = if m.provider == LocalProvider::Ollama {
                db_match
                    && self
                        .last_discovery
                        .ollama_baked_tags
                        .contains(&calibrated_name)
            } else {
                db_match
            };
            let is_stale = !is_trained
                && db_rec
                    .as_ref()
                    .map(|r| r.smoke_test_passed)
                    .unwrap_or(false);

            if m.id == self.config.base_model && m.provider == self.active_provider {
                active_trained = is_trained;
                active_calibrated_name = calibrated_name.clone();
            }

            let size_gb = m
                .size_bytes
                .map(|b| (b as f32) / (1024.0 * 1024.0 * 1024.0));
            let ram_fit = match estimate_ram_fit(m.size_bytes, self.usable_ram_mb) {
                RamFitLevel::Optimal => "Optimal",
                RamFitLevel::Tight => "Tight",
                RamFitLevel::RiskOom => "RiskOOM",
                RamFitLevel::Unknown => "Unknown",
            }
            .to_string();

            roster.push(ModelRosterEntry {
                id: m.id.clone(),
                provider: prov_str.to_string(),
                endpoint: m.endpoint.clone(),
                size_gb,
                ram_fit,
                supports_vision: m.supports_vision,
                is_trained,
                is_stale,
                calibrated_model_name: calibrated_name,
            });
        }

        self.active_is_trained = active_trained;
        self.config.model_name = active_calibrated_name;

        let _ = self
            .event_tx
            .send(EngineEvent::ModelsDiscovered {
                models: roster,
                active_model: self.config.base_model.clone(),
                active_provider: self.active_provider.as_str().to_string(),
                active_is_trained: self.active_is_trained,
                active_providers: self.last_discovery.active_providers.clone(),
            })
            .await;

        self.refresh_active_vision_and_skills().await;
    }

    async fn refresh_active_vision_and_skills(&mut self) {
        let mut supports_vision = self
            .last_discovery
            .models
            .iter()
            .find(|m| m.id == self.config.base_model && m.provider == self.active_provider)
            .and_then(|m| m.supports_vision);

        if supports_vision.is_none() && self.active_provider == LocalProvider::Ollama {
            if let Ok(info) = self
                .vision_cache
                .probe_capability(&self.llm, &self.config.model_name)
                .await
            {
                supports_vision = Some(info.supports_vision);
            }
        }

        if self.active_provider == LocalProvider::Ollama {
            let show_target = if self.active_is_trained {
                &self.config.model_name
            } else {
                &self.config.base_model
            };
            self.active_kv_arch = match self.llm.show_model(show_target).await {
                Ok(show) => show.model_info.as_ref().and_then(parse_kv_architecture),
                Err(_) => None,
            };
        } else {
            self.active_kv_arch = None;
        }

        self.active_supports_vision = supports_vision.unwrap_or(false);
        let cli_report = probe_all_clis();
        let (avail, _) =
            probe_skills_availability(&self.manifests, &cli_report, self.active_supports_vision);
        self.availability = avail;

        let statuses = self.build_skill_statuses();
        let _ = self
            .event_tx
            .send(EngineEvent::SkillStatusesUpdated(statuses))
            .await;

        self.emit_optimization_telemetry().await;
    }

    async fn emit_optimization_telemetry(&self) {
        let size_bytes = self
            .last_discovery
            .models
            .iter()
            .find(|m| m.id == self.config.base_model && m.provider == self.active_provider)
            .and_then(|m| m.size_bytes);
        let profile = build_model_profile_with_cores(
            &self.config.base_model,
            size_bytes,
            self.usable_ram_mb,
            physical_core_count(),
        );
        let optimal_ctx = compute_optimal_num_ctx(
            self.active_kv_arch.as_ref(),
            size_bytes,
            self.usable_ram_mb,
            profile.recommended_kv_quant,
        );
        let env_optimized = EnvChecker::check_windows_env().all_satisfied();
        let _ = self
            .event_tx
            .send(EngineEvent::OptimizationTelemetry {
                tier: profile.tier.as_str().to_string(),
                kv_quant: profile.recommended_kv_quant.to_string(),
                num_ctx: optimal_ctx,
                num_keep: profile.recommended_num_keep,
                num_thread: profile.num_thread,
                num_batch: profile.num_batch,
                keep_alive: profile.recommended_keep_alive.to_string(),
                env_optimized,
            })
            .await;
    }

    async fn emit_process_advisor(&self) {
        let raw = scan_heavy_user_processes(8);
        let processes: Vec<HeavyProcessEntry> = raw
            .into_iter()
            .map(|p| HeavyProcessEntry {
                pid: p.pid,
                name: p.name,
                rss_mb: p.rss_mb,
                is_pinned_llm: p.is_pinned_llm,
            })
            .collect();

        let heaviest_user = processes.iter().find(|p| !p.is_pinned_llm);
        let recommendation = if self.last_ram_avail_mb < 1843 {
            if let Some(top) = heaviest_user {
                format!(
                    "RAM avail {} MB (<1.8 GB). Pertimbangkan tutup '{}' ({} MB) sebelum menjalankan model.",
                    self.last_ram_avail_mb, top.name, top.rss_mb
                )
            } else {
                format!(
                    "RAM avail {} MB (<1.8 GB). Gunakan model 4B-7B atau kurangi beban aplikasi.",
                    self.last_ram_avail_mb
                )
            }
        } else if let Some(top) = heaviest_user {
            format!(
                "RAM aman ({} MB bebas). Aplikasi terberat: {} ({} MB).",
                self.last_ram_avail_mb, top.name, top.rss_mb
            )
        } else {
            format!(
                "RAM aman ({} MB bebas). Tidak ada aplikasi berat terdeteksi.",
                self.last_ram_avail_mb
            )
        };

        let _ = self
            .event_tx
            .send(EngineEvent::ProcessAdvisorUpdated {
                processes,
                ram_avail_mb: self.last_ram_avail_mb,
                ram_usable_mb: self.usable_ram_mb,
                recommendation,
            })
            .await;
    }

    fn build_skill_statuses(&self) -> Vec<SkillRuntimeStatus> {
        self.manifests
            .iter()
            .map(|m| {
                let enabled = !self.disabled_skills.contains(&m.id);
                let cli_available = self.availability.get(&m.id).copied().unwrap_or(true);
                let status_label = if m.requires_vision && !self.active_supports_vision {
                    "No Vision".to_string()
                } else if cli_available {
                    "Ready".to_string()
                } else {
                    "Missing CLI".to_string()
                };
                let install_hint = if m.requires_vision {
                    "Membutuhkan model Vision (mis. qwen3.5)".to_string()
                } else if m.requires_cli.is_empty() {
                    "Built-in".to_string()
                } else {
                    format!("Install CLI: {}", m.requires_cli.join(", "))
                };
                SkillRuntimeStatus {
                    id: m.id.clone(),
                    enabled,
                    cli_available,
                    status_label,
                    domain: m.when_block.lines().next().unwrap_or(&m.id).trim().to_string(),
                    install_hint,
                }
            })
            .collect()
    }

    async fn handle_command(
        &mut self,
        command: UiCommand,
        cmd_rx: &mut mpsc::Receiver<UiCommand>,
    ) {
        match command {
            UiCommand::SetPaceMode(mode) => self.pace_mode = mode,
            UiCommand::SetThinkingVisible(vis) => self.thinking_visible = vis,
            UiCommand::SetThinkingEnabled(enabled) => {
                self.thinking_enabled = enabled;
                let _ = self
                    .memory
                    .set_setting("thinking_enabled", if enabled { "true" } else { "false" });
                let _ = self
                    .event_tx
                    .send(EngineEvent::ThinkingEnabledChanged(enabled))
                    .await;
                self.emit_toast(
                    "INFO",
                    if enabled {
                        "Thinking mode aktif (model akan bernalar sebelum menjawab)."
                    } else {
                        "Thinking mode nonaktif (respon cepat)."
                    },
                )
                .await;
            }
            UiCommand::NewSession => {
                let new_id = format!("session-{}", now_unix_secs());
                self.active_session_id = new_id.clone();
                let _ = self
                    .event_tx
                    .send(EngineEvent::SessionLoaded {
                        session_id: new_id,
                        messages: Vec::new(),
                    })
                    .await;
                self.emit_sessions_updated().await;
            }
            UiCommand::LoadSession { session_id } => {
                self.active_session_id = session_id.clone();
                let stored = self
                    .memory
                    .load_session_messages(&session_id, 40)
                    .unwrap_or_default();
                let messages = stored
                    .into_iter()
                    .map(|m| LoadedSessionMessage {
                        role: m.role,
                        raw_content: m.raw_content,
                        thinking_content: m.thinking_content,
                        thinking_duration_ms: m.thinking_duration_ms,
                        thinking_tokens: m.thinking_tokens,
                        reported_skills: m.reported_skills,
                        actual_skills: m.actual_skills,
                        audit_status: m.audit_status,
                    })
                    .collect();
                let _ = self
                    .event_tx
                    .send(EngineEvent::SessionLoaded {
                        session_id,
                        messages,
                    })
                    .await;
                self.emit_sessions_updated().await;
            }
            UiCommand::DeleteSession { session_id } => {
                if let Err(e) = self.memory.delete_session_and_reclaim(&session_id) {
                    self.emit_toast("WARN", &format!("Gagal menghapus sesi: {e}"))
                        .await;
                } else {
                    if self.active_session_id == session_id {
                        let next_id = self
                            .memory
                            .list_sessions_with_sizes()
                            .ok()
                            .and_then(|v| v.into_iter().next().map(|s| s.id))
                            .unwrap_or_else(|| format!("session-{}", now_unix_secs()));
                        self.active_session_id = next_id.clone();
                        let _ = self
                            .event_tx
                            .send(EngineEvent::SessionLoaded {
                                session_id: next_id,
                                messages: Vec::new(),
                            })
                            .await;
                    }
                    self.emit_sessions_updated().await;
                    self.emit_toast("INFO", "Sesi & data lokal berhasil dihapus.")
                        .await;
                }
            }
            UiCommand::RefreshSessions => {
                self.emit_sessions_updated().await;
            }
            UiCommand::ApplyOllamaEnvOptimization { kv_cache_type } => {
                let kv = kv_cache_type.as_deref().unwrap_or("q8_0");
                match apply_ollama_env_optimization(kv) {
                    Ok(summary) => {
                        let msg = format!(
                            "{summary} — Restart Ollama agar optimasi aktif penuh."
                        );
                        self.emit_log("INFO", "OPT", &msg).await;
                        self.emit_toast("INFO", &msg).await;
                    }
                    Err(e) => {
                        self.emit_log("WARN", "OPT", &e).await;
                        self.emit_toast("WARN", &format!("Gagal set env Ollama: {e}"))
                            .await;
                    }
                }
                self.emit_optimization_telemetry().await;
            }
            UiCommand::InstallGithubSkill { repo_or_url } => {
                match Box::pin(install_skill_from_github(&repo_or_url)).await {
                    Ok(manifest) => {
                        let id = manifest.id.clone();
                        self.router.upsert_skill(manifest.clone());
                        if let Some(existing) =
                            self.manifests.iter_mut().find(|m| m.id == manifest.id)
                        {
                            *existing = manifest;
                        } else {
                            self.manifests.push(manifest);
                        }
                        let cli_report = probe_all_clis();
                        let (avail, _) = probe_skills_availability(
                            &self.manifests,
                            &cli_report,
                            self.active_supports_vision,
                        );
                        self.availability = avail;
                        let statuses = self.build_skill_statuses();
                        let _ = self
                            .event_tx
                            .send(EngineEvent::SkillStatusesUpdated(statuses))
                            .await;
                        let msg = format!("Skill '{id}' berhasil di-install dari GitHub!");
                        self.emit_log("INFO", "SKILL", &msg).await;
                        self.emit_toast("INFO", &msg).await;
                        let _ = self
                            .event_tx
                            .send(EngineEvent::GithubSkillInstallResult {
                                ok: true,
                                message: msg,
                            })
                            .await;
                    }
                    Err(e) => {
                        let msg = format!("Gagal install skill: {e}");
                        self.emit_log("WARN", "SKILL", &msg).await;
                        self.emit_toast("WARN", &msg).await;
                        let _ = self
                            .event_tx
                            .send(EngineEvent::GithubSkillInstallResult {
                                ok: false,
                                message: msg,
                            })
                            .await;
                    }
                }
            }
            UiCommand::ToggleSkill { skill_id, enabled } => {
                if enabled {
                    self.disabled_skills.remove(&skill_id);
                } else {
                    self.disabled_skills.insert(skill_id);
                }
                let statuses = self.build_skill_statuses();
                let _ = self
                    .event_tx
                    .send(EngineEvent::SkillStatusesUpdated(statuses))
                    .await;
            }
            UiCommand::ReprobeSkills => {
                let cli_report = probe_all_clis();
                let (avail, _) = probe_skills_availability(
                    &self.manifests,
                    &cli_report,
                    self.active_supports_vision,
                );
                self.availability = avail;
                let statuses = self.build_skill_statuses();
                let _ = self
                    .event_tx
                    .send(EngineEvent::SkillStatusesUpdated(statuses))
                    .await;
                self.emit_toast("INFO", "CLI dependency probe updated").await;
            }
            UiCommand::RepairMissingClis => {
                let skills_to_fix: Vec<String> = self
                    .manifests
                    .iter()
                    .filter(|m| {
                        !m.requires_vision && !self.availability.get(&m.id).copied().unwrap_or(true)
                    })
                    .map(|m| m.id.clone())
                    .collect();

                if skills_to_fix.is_empty() {
                    self.emit_toast("INFO", "Semua CLI skill sudah terpasang.")
                        .await;
                } else {
                    let tx = self.event_tx.clone();
                    let results = Box::pin(repair_missing_clis(&skills_to_fix, move |line| {
                        let _ = tx.try_send(EngineEvent::LogAppended(StructuredLogEntry {
                            timestamp: now_unix_secs().to_string(),
                            level: "INFO".to_string(),
                            tag: "CLI_REPAIR".to_string(),
                            message: line,
                        }));
                    }))
                    .await;

                    let cli_report = probe_all_clis();
                    let (avail, _) = probe_skills_availability(
                        &self.manifests,
                        &cli_report,
                        self.active_supports_vision,
                    );
                    self.availability = avail;
                    let statuses = self.build_skill_statuses();
                    let _ = self
                        .event_tx
                        .send(EngineEvent::SkillStatusesUpdated(statuses))
                        .await;

                    let ok_count = results.iter().filter(|r| r.ok).count();
                    let fail_notes: Vec<String> = results
                        .iter()
                        .filter(|r| !r.ok)
                        .map(|r| format!("{}: {}", r.skill_id, r.detail))
                        .collect();
                    let summary = if fail_notes.is_empty() {
                        format!("Berhasil memasang {ok_count} CLI skill.")
                    } else {
                        format!(
                            "Terpasang: {ok_count}/{}. Catatan: {}",
                            results.len(),
                            fail_notes.join(" | ")
                        )
                    };
                    self.emit_log("INFO", "CLI_REPAIR", &summary).await;
                    let level = if ok_count > 0 && fail_notes.is_empty() {
                        "INFO"
                    } else {
                        "WARN"
                    };
                    self.emit_toast(level, &summary).await;
                }
            }
            UiCommand::RefreshModels { custom_endpoint } => {
                self.refresh_models_and_emit(custom_endpoint.as_deref()).await;
                self.emit_process_advisor().await;
            }
            UiCommand::SelectModel {
                base_model,
                provider,
                endpoint,
            } => {
                self.config.base_model = base_model.clone();
                self.active_provider = parse_provider(&provider);
                self.active_endpoint = endpoint.clone();
                self.config.model_name =
                    self.resolve_calibrated_model_name(&base_model, self.active_provider);
                let _ = self.memory.set_setting("base_model", &base_model);
                let _ = self.memory.set_setting("active_provider", &provider);
                let _ = self.memory.set_setting("active_endpoint", &endpoint);
                self.emit_models_roster().await;
                let _ = self
                    .event_tx
                    .send(EngineEvent::ProfileLoaded {
                        user_name: self.user_name.clone(),
                        workspace_path: self.config.workspace_root.clone(),
                        base_model: self.config.base_model.clone(),
                        calibrated_model: self.config.model_name.clone(),
                        needs_calibration: !self.active_is_trained,
                    })
                    .await;
                self.emit_toast("INFO", &format!("Active model: {base_model} ({provider})"))
                    .await;
            }
            UiCommand::StartModelTraining {
                base_model,
                provider,
                endpoint,
            } => {
                Box::pin(self.execute_training_pipeline(base_model, provider, endpoint, cmd_rx))
                    .await;
            }
            UiCommand::CancelModelTraining => {}
            UiCommand::RefreshProcessAdvisor => {
                self.emit_process_advisor().await;
            }
            UiCommand::CloseProcessSafe { pid } => {
                match close_process_gracefully(pid) {
                    Ok(true) => {
                        self.emit_toast("INFO", &format!("Sent WM_CLOSE to PID {pid}")).await;
                    }
                    Ok(false) => {
                        self.emit_toast("WARN", &format!("No top-level window found for PID {pid}"))
                            .await;
                    }
                    Err(e) => {
                        self.emit_toast("WARN", &e).await;
                    }
                }
                self.emit_process_advisor().await;
            }
            UiCommand::ForceKillProcess { pid } => {
                match force_terminate_process(pid) {
                    Ok(()) => {
                        self.emit_toast("INFO", &format!("Terminated PID {pid}")).await;
                    }
                    Err(e) => {
                        self.emit_toast("WARN", &e).await;
                    }
                }
                self.emit_process_advisor().await;
            }
            UiCommand::SwitchWorkspace(path) => {
                self.config.workspace_root = path.clone();
                self.safety_gate = RiskClassifier::new(Some(path.clone()));
                let _ = self
                    .memory
                    .set_setting("workspace_path", &path.to_string_lossy());
                let _ = self
                    .event_tx
                    .send(EngineEvent::ProfileLoaded {
                        user_name: self.user_name.clone(),
                        workspace_path: self.config.workspace_root.clone(),
                        base_model: self.config.base_model.clone(),
                        calibrated_model: self.config.model_name.clone(),
                        needs_calibration: !self.active_is_trained,
                    })
                    .await;
                self.emit_toast(
                    "INFO",
                    &format!(
                        "Workspace aktif diubah ke: {}",
                        self.config.workspace_root.display()
                    ),
                )
                .await;
            }
            UiCommand::CompleteOnboarding {
                user_name,
                workspace_path,
            } => {
                let clean_name = if user_name.trim().is_empty() {
                    "User".to_string()
                } else {
                    user_name.trim().to_string()
                };
                self.user_name = clean_name.clone();
                self.config.workspace_root = workspace_path.clone();
                self.safety_gate = RiskClassifier::new(Some(workspace_path.clone()));
                let _ = self.memory.set_user_name(&clean_name);
                let _ = self
                    .memory
                    .set_setting("workspace_path", &workspace_path.to_string_lossy());
                let _ = self.memory.set_onboarding_completed(true);

                self.emit_models_roster().await;
                let _ = self
                    .event_tx
                    .send(EngineEvent::ProfileLoaded {
                        user_name: clean_name,
                        workspace_path,
                        base_model: self.config.base_model.clone(),
                        calibrated_model: self.config.model_name.clone(),
                        needs_calibration: !self.active_is_trained,
                    })
                    .await;
            }
            UiCommand::UpdateUserProfile {
                user_name,
                base_model,
            } => {
                if !user_name.trim().is_empty() {
                    self.user_name = user_name.trim().to_string();
                    let _ = self.memory.set_user_name(&self.user_name);
                }
                if !base_model.trim().is_empty() {
                    self.config.base_model = base_model.trim().to_string();
                    let _ = self.memory.set_setting("base_model", &self.config.base_model);
                }
                self.emit_models_roster().await;
                let _ = self
                    .event_tx
                    .send(EngineEvent::ProfileLoaded {
                        user_name: self.user_name.clone(),
                        workspace_path: self.config.workspace_root.clone(),
                        base_model: self.config.base_model.clone(),
                        calibrated_model: self.config.model_name.clone(),
                        needs_calibration: !self.active_is_trained,
                    })
                    .await;
                self.emit_toast("INFO", "Profile & model settings saved").await;
            }
            UiCommand::UnloadModelNow => {
                let _ = reap_agent_browser();
                match self.llm.unload_model(&self.config.model_name).await {
                    Ok(()) => {
                        self.emit_log("INFO", "GUARD", "Model unloaded and agent-browser reaped")
                            .await;
                        self.emit_toast("INFO", "Model unloaded from RAM (~6 GB freed)")
                            .await;
                    }
                    Err(e) => {
                        self.emit_log("WARN", "GUARD", &e.to_string()).await;
                        self.emit_toast("WARN", &format!("Unload failed: {e}"))
                            .await;
                    }
                }
            }
            UiCommand::UndoLastTurn { session_id } => {
                match undo_last_turn_db(&self.memory, &session_id) {
                    Ok((turn_id, paths)) => {
                        let msg = format!("Restored {} file(s) from turn {turn_id}", paths.len());
                        self.emit_log("INFO", "UNDO", &msg).await;
                        self.emit_toast("INFO", &msg).await;
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        self.emit_log("WARN", "UNDO", &msg).await;
                        self.emit_toast("WARN", &msg).await;
                    }
                }
            }
            UiCommand::PauseForBreak {
                unload_model_immediately,
            } => {
                self.execute_pause(unload_model_immediately, "user_click")
                    .await;
            }
            UiCommand::ResumeFromCheckpoint { session_id, .. } => {
                Box::pin(self.execute_resume(&session_id, cmd_rx)).await;
            }
            UiCommand::RunOneClickCalibration { base_model } => {
                let target_model =
                    self.resolve_calibrated_model_name(&base_model, self.active_provider);
                if base_model == self.config.base_model {
                    self.config.model_name = target_model.clone();
                }
                let _ = self
                    .event_tx
                    .send(EngineEvent::CalibrationProgress {
                        step: 1,
                        total: 2,
                        message: format!(
                            "Baking {} from {} (for {})...",
                            target_model, base_model, self.user_name
                        ),
                        done: false,
                        success: true,
                    })
                    .await;
                let size_bytes = self
                    .last_discovery
                    .models
                    .iter()
                    .find(|m| m.id == base_model && m.provider == self.active_provider)
                    .and_then(|m| m.size_bytes);
                let pro = ProCalibrationProfile::from_model(
                    &base_model,
                    size_bytes,
                    self.usable_ram_mb,
                    physical_core_count(),
                );
                let mut cfg = CalibrationConfig::from_rules_file(&self.config.rules_path)
                    .unwrap_or_default();
                cfg.base_model = base_model;
                cfg.target_model = target_model;
                cfg.user_name = self.user_name.clone();
                cfg.num_ctx = pro.num_ctx;
                cfg.num_predict = pro.num_predict;
                cfg.min_p = pro.min_p;
                cfg.top_p = pro.top_p;
                cfg.top_k = pro.top_k;
                cfg.num_thread = pro.num_thread;
                cfg.num_batch = pro.num_batch;
                cfg.temperature = pro.temperature;
                cfg.repeat_penalty = pro.repeat_penalty;
                match Box::pin(calibrate_brain(&self.llm, &cfg, CancellationToken::new())).await {
                    Ok(report) => {
                        let _ = self
                            .event_tx
                            .send(EngineEvent::CalibrationProgress {
                                step: 2,
                                total: 2,
                                message: format!(
                                    "Calibrated {} (smoke_ok={})",
                                    report.model, report.smoke_test_passed
                                ),
                                done: true,
                                success: report.smoke_test_passed,
                            })
                            .await;
                    }
                    Err(e) => {
                        let _ = self
                            .event_tx
                            .send(EngineEvent::CalibrationProgress {
                                step: 2,
                                total: 2,
                                message: format!("Calibration failed: {e}"),
                                done: true,
                                success: false,
                            })
                            .await;
                    }
                }
            }
            UiCommand::SendPrompt {
                session_id,
                text,
                image_path,
            } => {
                Box::pin(self.run_prompt_turn(session_id, text, image_path, None, cmd_rx)).await;
            }
            UiCommand::ApproveTool { .. } => {}
        }
    }

    async fn execute_training_pipeline(
        &mut self,
        base_model: String,
        provider: String,
        endpoint: String,
        cmd_rx: &mut mpsc::Receiver<UiCommand>,
    ) {
        let prov = parse_provider(&provider);
        let target_model = if prov == LocalProvider::Ollama {
            calibrated_model_slug(&base_model)
        } else {
            base_model.clone()
        };

        let size_bytes = self
            .last_discovery
            .models
            .iter()
            .find(|m| m.id == base_model && m.provider == prov)
            .and_then(|m| m.size_bytes);
        let pro = ProCalibrationProfile::from_model(
            &base_model,
            size_bytes,
            self.usable_ram_mb,
            physical_core_count(),
        );
        let mut cfg = CalibrationConfig::from_rules_file(&self.config.rules_path).unwrap_or_default();
        cfg.base_model = base_model.clone();
        cfg.target_model = target_model.clone();
        cfg.user_name = self.user_name.clone();
        cfg.num_ctx = pro.num_ctx;
        cfg.num_predict = pro.num_predict;
        cfg.min_p = pro.min_p;
        cfg.top_p = pro.top_p;
        cfg.top_k = pro.top_k;
        cfg.num_thread = pro.num_thread;
        cfg.num_batch = pro.num_batch;
        cfg.temperature = pro.temperature;
        cfg.repeat_penalty = pro.repeat_penalty;

        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();
        let tx = self.event_tx.clone();
        let bm_clone = base_model.clone();
        let usable = self.usable_ram_mb;
        let ep_clone = endpoint.clone();

        let fut = run_training_pipeline(
            prov,
            &ep_clone,
            &cfg,
            usable,
            move |pct, stage, line| {
                let _ = tx.try_send(EngineEvent::TrainingProgress {
                    base_model: bm_clone.clone(),
                    percent: pct,
                    stage: stage.to_string(),
                    log_line: line,
                    finished: false,
                    success: false,
                });
            },
            cancel_clone,
        );
        tokio::pin!(fut);

        let result = loop {
            tokio::select! {
                res = &mut fut => break res,
                Some(cmd) = cmd_rx.recv() => {
                    if matches!(cmd, UiCommand::CancelModelTraining) {
                        cancel.cancel();
                    }
                }
            }
        };

        match result {
            Ok(report) => {
                let rec = CalibratedModelRecord {
                    base_model: base_model.clone(),
                    provider: prov.as_str().to_string(),
                    calibrated_model_name: report.model.clone(),
                    rules_sha256: report.rules_sha256.clone(),
                    user_name: self.user_name.clone(),
                    smoke_test_passed: report.smoke_test_passed,
                    calibrated_at: now_unix_secs(),
                };
                let _ = self.memory.upsert_calibrated_model(&rec);

                self.config.base_model = base_model.clone();
                self.active_provider = prov;
                self.active_endpoint = endpoint;
                self.config.model_name = report.model.clone();
                self.active_is_trained = report.smoke_test_passed;

                if prov == LocalProvider::Ollama && report.smoke_test_passed {
                    self.last_discovery
                        .ollama_baked_tags
                        .insert(report.model.clone());
                }

                let _ = self
                    .event_tx
                    .send(EngineEvent::TrainingProgress {
                        base_model,
                        percent: 100,
                        stage: "Certified".to_string(),
                        log_line: format!(
                            "Model '{}' certified (smoke_ok={})",
                            report.model, report.smoke_test_passed
                        ),
                        finished: true,
                        success: report.smoke_test_passed,
                    })
                    .await;

                self.emit_models_roster().await;
                let _ = self
                    .event_tx
                    .send(EngineEvent::ProfileLoaded {
                        user_name: self.user_name.clone(),
                        workspace_path: self.config.workspace_root.clone(),
                        base_model: self.config.base_model.clone(),
                        calibrated_model: self.config.model_name.clone(),
                        needs_calibration: !self.active_is_trained,
                    })
                    .await;
            }
            Err(e) => {
                let _ = self
                    .event_tx
                    .send(EngineEvent::TrainingProgress {
                        base_model,
                        percent: 0,
                        stage: "Failed".to_string(),
                        log_line: format!("Training failed: {e}"),
                        finished: true,
                        success: false,
                    })
                    .await;
            }
        }
    }

    async fn execute_pause(&mut self, unload_model_immediately: bool, reason: &str) {
        if let Some(turn) = &self.active_turn {
            turn.cancel.cancel();
        }

        let tx = self.event_tx.clone();
        let _clean = self
            .lifecycle
            .request_pause(|st| {
                let _ = tx.try_send(EngineEvent::LifecycleChanged(st));
            })
            .await;

        let _ = reap_agent_browser();
        if unload_model_immediately {
            let _ = self.llm.unload_model(&self.config.model_name).await;
        }

        if let Some(turn) = self.active_turn.take() {
            let executed_tools: Vec<DbExecutedToolRecord> = turn
                .idempotency
                .records()
                .iter()
                .map(|r| DbExecutedToolRecord {
                    hash: r.call_hash.clone(),
                    name: r.tool_name.clone(),
                    summary: r.summary.clone(),
                })
                .collect();

            let cp = SessionCheckpoint {
                session_id: turn.session_id,
                lifecycle_state: "paused_for_break".to_string(),
                partial_thinking: turn.partial_thinking,
                partial_response: turn.partial_response,
                active_skills: turn.active_skills,
                pending_tools: Vec::new(),
                executed_tools,
                model_was_unloaded: unload_model_immediately,
                pause_reason: reason.to_string(),
                created_at: now_unix_secs(),
            };
            if let Err(e) = self.memory.save_checkpoint(&cp) {
                self.emit_log("WARN", "CHECKPOINT", &e.to_string()).await;
            }
        }
    }

    async fn execute_resume(&mut self, session_id: &str, cmd_rx: &mut mpsc::Receiver<UiCommand>) {
        let tx = self.event_tx.clone();
        self.lifecycle.begin_resume(|st| {
            let _ = tx.try_send(EngineEvent::LifecycleChanged(st));
        });

        let Ok(Some(cp)) = self.memory.load_checkpoint(session_id) else {
            self.emit_log("WARN", "RESUME", "No checkpoint found to resume")
                .await;
            self.set_lifecycle(AgentLifecycleState::Idle).await;
            return;
        };

        let mut idempotency = IdempotencyGuard::default();
        for t in &cp.executed_tools {
            idempotency.record_execution(&t.name, &t.hash, &t.summary, true);
        }

        let resume_prompt = format!(
            "Lanjutkan tugas sebelumnya dari titik berhenti.\nPartial response sebelumnya:\n{}",
            cp.partial_response
        );
        let _ = self.memory.delete_checkpoint(session_id);
        Box::pin(self.run_prompt_turn(
            session_id.to_string(),
            resume_prompt,
            None,
            Some(idempotency),
            cmd_rx,
        ))
        .await;
    }

    async fn run_prompt_turn(
        &mut self,
        session_id: String,
        user_text: String,
        image_path: Option<PathBuf>,
        resumed_guard: Option<IdempotencyGuard>,
        cmd_rx: &mut mpsc::Receiver<UiCommand>,
    ) {
        self.turn_counter += 1;
        let turn_id = self.turn_counter;
        self.active_session_id = session_id.clone();

        // Persist session & user message locally (Pillar 5)
        let _ = self.memory.ensure_session(
            &session_id,
            &self.config.workspace_root.to_string_lossy(),
            &self.config.model_name,
            &user_text,
        );
        let _ = self.memory.save_message(
            &session_id,
            &StoredMessage {
                id: 0,
                role: "user".to_string(),
                raw_content: user_text.clone(),
                thinking_content: String::new(),
                thinking_duration_ms: 0,
                thinking_tokens: 0,
                reported_skills: String::new(),
                actual_skills: String::new(),
                audit_status: String::new(),
                created_at: now_unix_secs(),
            },
        );
        self.emit_sessions_updated().await;

        self.live_metrics.is_llm_busy.store(true, Ordering::Relaxed);
        self.live_metrics.tokens_per_sec_x100.store(0, Ordering::Relaxed);
        self.live_metrics
            .ctx_limit
            .store(self.budgeter.num_ctx, Ordering::Relaxed);

        // 1. Pre-flight Vision Check (FR-06.2 / FR-06.3)
        let mut prepared_images: Option<Vec<String>> = None;
        if let Some(ref img_path) = image_path {
            match prepare_image_from_path(
                &self.llm,
                &self.vision_cache,
                &self.config.model_name,
                img_path,
            )
            .await
            {
                Ok(prep) => {
                    prepared_images = Some(vec![prep.base64_payload]);
                }
                Err(err) => {
                    let filename = img_path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let reason = err.to_string();
                    self.emit_log("WARN", "VISION", &reason).await;
                    let _ = self
                        .event_tx
                        .send(EngineEvent::VisionRejected {
                            model: self.config.model_name.clone(),
                            filename,
                            reason,
                        })
                        .await;
                    self.set_lifecycle(AgentLifecycleState::Idle).await;
                    return;
                }
            }
        }

        // 2. Skill Routing (< 2 ms) — Block 1/3
        let _ = self
            .event_tx
            .send(EngineEvent::ProcessingStage {
                block: 1,
                total_blocks: 3,
                label: "Block 1/3: Micro-Plan & Routing".to_string(),
            })
            .await;
        self.set_lifecycle(AgentLifecycleState::RoutingSkills).await;
        let mut effective_avail = self.availability.clone();
        for disabled in &self.disabled_skills {
            effective_avail.insert(disabled.clone(), false);
        }
        let signals = if image_path.is_some() {
            vec!["has_image".to_string()]
        } else {
            Vec::new()
        };
        let route = self.router.route(&user_text, &signals, &effective_avail);
        let active_size_bytes = self
            .last_discovery
            .models
            .iter()
            .find(|m| m.id == self.config.base_model && m.provider == self.active_provider)
            .and_then(|m| m.size_bytes);
        let model_profile = build_model_profile_with_cores(
            &self.config.base_model,
            active_size_bytes,
            self.usable_ram_mb,
            physical_core_count(),
        );
        let optimal_ctx = compute_optimal_num_ctx(
            self.active_kv_arch.as_ref(),
            active_size_bytes,
            self.usable_ram_mb,
            model_profile.recommended_kv_quant,
        );
        let effective_num_ctx = self.budgeter.num_ctx.min(optimal_ctx);
        self.live_metrics
            .ctx_limit
            .store(effective_num_ctx, Ordering::Relaxed);
        let fast_path = is_conversational_fast_path(&user_text, &route.active_skills);
        let mut tool_schemas = if fast_path {
            self.emit_log(
                "INFO",
                "OPT",
                "Zero-Tool Fast Path aktif (0 tool schema tokens untuk TTFT maksimal)",
            )
            .await;
            Vec::new()
        } else {
            let mut schemas =
                build_tool_schemas_with_limit(&route.allowed_tools, model_profile.max_tools_per_turn);
            if !schemas.iter().any(|s| s["function"]["name"] == "load_skill") {
                if let Some(ls) = tool_schema_for("load_skill") {
                    schemas.push(ls);
                }
            }
            schemas
        };
        let _ = &mut tool_schemas;

        if model_profile.is_tight_12b_plus && self.last_ram_avail_mb < model_profile.min_free_ram_mb
        {
            let warn_msg = format!(
                "RAM tersedia {} MB (< {} MB untuk model 12B+). Tutup aplikasi berat di Models & Training → Process RAM Advisor agar tidak terpotong.",
                self.last_ram_avail_mb, model_profile.min_free_ram_mb
            );
            self.emit_log("WARN", "GUARD", &warn_msg).await;
            self.emit_toast("WARN", &warn_msg).await;
        }

        self.active_turn = Some(ActiveTurnState {
            session_id: session_id.clone(),
            turn_id,
            cancel: CancellationToken::new(),
            partial_thinking: String::new(),
            partial_response: String::new(),
            active_skills: route.active_skills.clone(),
            idempotency: resumed_guard.unwrap_or_default(),
            loop_breaker: LoopBreaker::default(),
        });

        // 3. Recall Top-3 Episodic Lessons + Skill Corrections
        let mut addendum_parts = Vec::new();
        addendum_parts.push(format!(
            "WORKSPACE_ROOT: {}\nUSER_NAME: {}",
            self.config.workspace_root.display(),
            self.user_name
        ));
        let catalog_line = self.router.compact_catalog_index();
        if !catalog_line.is_empty() {
            addendum_parts.push(format!(
                "[SKILL_CATALOG] {catalog_line}\nJika saat berpikir kamu butuh skill tambahan dari katalog, panggil tool load_skill(skill_id) agar instruksinya langsung aktif."
            ));
        }
        if !route.active_skills.is_empty() {
            addendum_parts.push(format!("ACTIVE_SKILLS: {}", route.active_skills.join(", ")));
            addendum_parts.push(
                "STAGED_DIRECTIVE: Kerjakan secara terstruktur dalam 3 tahap (1. Micro-Plan singkat, 2. Eksekusi tool terarah, 3. Sintesis & verifikasi bukti)."
                    .to_string(),
            );
            for skill_id in &route.active_skills {
                if let Some(manifest) = self.manifests.iter().find(|m| &m.id == skill_id) {
                    if !manifest.raw_body.trim().is_empty() {
                        addendum_parts.push(format!(
                            "[MICRO_SKILL:{skill_id}]\n{}",
                            manifest.raw_body.trim()
                        ));
                    }
                }
                if let Ok(corrs) = self.memory.get_skill_corrections(skill_id) {
                    for c in corrs.into_iter().take(2) {
                        addendum_parts.push(format!("[FIX:{skill_id}] {}", c.fix_instruction));
                    }
                }
            }
        }
        if let Ok(lessons) = self.memory.recall_top_lessons("*", &user_text) {
            for lesson in lessons {
                addendum_parts.push(format!("[LESSON] {}", lesson.lesson_text));
            }
        }
        if let Some(turn) = &self.active_turn {
            if let Some(resume_block) = turn.idempotency.format_resume_block() {
                addendum_parts.push(resume_block);
            }
        }

        // Live episodic learning: detect user corrections and persist to SQLite (best-effort).
        if let Some(marker) = detect_user_correction(&user_text) {
            let _ = self.memory.distill_and_insert_lesson(
                "*",
                "user_correction",
                marker,
                &user_text,
            );
        }

        let index0_system = if self.active_provider == LocalProvider::Ollama && self.active_is_trained {
            // Leave empty so Ollama uses its baked Modelfile SYSTEM prompt untouched.
            String::new()
        } else {
            let tpl = load_builtin_core_prompt(Some(&self.config.rules_path))
                .unwrap_or_else(|_| CalibrationConfig::default().system_prompt);
            tpl.replace("{{USER_NAME}}", &self.user_name)
        };

        let addendum = (!addendum_parts.is_empty()).then(|| addendum_parts.join("\n"));
        let mut history = vec![PromptMessage::user(&user_text)];

        // 4. Agentic Loop (LLM Stream <-> Tool Execution + Anti-Cutoff Auto-Continue)
        let mut auto_continues: u8 = 0;
        let mut full_turn_answer = String::new();
        let mut had_tool_error: Option<(String, String)> = None;
        let history_budget_55 = ((effective_num_ctx as f32) * 0.55) as u32;
        for _step in 0..8 {
            let Some(turn) = &self.active_turn else { break };
            let cancel = turn.cancel.clone();
            if estimate_messages_tokens(&history) > history_budget_55 && history.len() > 2 {
                history = compact_old_tool_outputs(&history);
            }
            let assembled = self.budgeter.assemble_kv_safe_prompt(
                &index0_system,
                addendum.as_deref(),
                None,
                &history,
            );
            let mut llm_messages: Vec<ChatMessage> = assembled
                .into_iter()
                .map(|m| match m.role {
                    PromptRole::System => ChatMessage::system(m.content),
                    PromptRole::User => ChatMessage::user(m.content),
                    PromptRole::Assistant => ChatMessage::assistant(m.content),
                    PromptRole::Tool => ChatMessage {
                        role: "tool".to_string(),
                        content: m.content,
                        ..Default::default()
                    },
                })
                .collect();

            if let Some(imgs) = prepared_images.take() {
                if let Some(last_user) = llm_messages.iter_mut().rev().find(|m| m.role == "user") {
                    last_user.images = Some(imgs);
                }
            }

            let request_model =
                if self.active_provider == LocalProvider::Ollama && !self.active_is_trained {
                    self.config.base_model.clone()
                } else {
                    self.config.model_name.clone()
                };
            let req = ChatRequest {
                model: request_model,
                messages: llm_messages,
                stream: true,
                think: model_profile.supports_think_param.then_some(self.thinking_enabled),
                tools: (!tool_schemas.is_empty()).then(|| tool_schemas.clone()),
                options: Some(ChatOptions {
                    num_ctx: Some(effective_num_ctx),
                    num_predict: Some(model_profile.recommended_num_predict),
                    min_p: Some(model_profile.min_p),
                    top_p: Some(model_profile.top_p),
                    top_k: Some(model_profile.top_k),
                    num_thread: Some(model_profile.num_thread),
                    num_batch: Some(model_profile.num_batch),
                    num_keep: Some(model_profile.recommended_num_keep),
                    use_mmap: Some(model_profile.use_mmap),
                    num_gpu: None,
                    temperature: Some(0.25),
                    repeat_penalty: Some(1.08),
                }),
                keep_alive: Some(serde_json::Value::String(
                    model_profile.recommended_keep_alive.to_string(),
                )),
            };

            self.set_lifecycle(AgentLifecycleState::LoadingModel).await;

            let stream_res = match self.active_provider {
                LocalProvider::Ollama => self.llm.chat_stream(req, cancel.clone()).await,
                LocalProvider::LmStudio | LocalProvider::LlamaCpp | LocalProvider::Custom => {
                    chat_stream_openai_compat(&self.active_endpoint, req, cancel.clone()).await
                }
            };

            let mut rx = match stream_res {
                Ok(rx) => rx,
                Err(e) => {
                    let err_str = e.to_string();
                    self.emit_log("ERROR", "LLM", &err_str).await;
                    let guidance = format!(
                        "SKILL YANG DIPAKAI: Tidak Ada (Direct)\n\n\
                        Gagal terhubung ke {} ({}).\n\
                        Pastikan runtime AI lokal berjalan dan pilih/train model di Tab 3 (Brain & Skills).\n\
                        Detail error: {err_str}",
                        self.active_provider.display_name(),
                        self.active_endpoint
                    );
                    let _ = self
                        .event_tx
                        .send(EngineEvent::FormattedStreamDelta(FormattedDelta::PlainText(
                            guidance,
                        )))
                        .await;
                    break;
                }
            };

            let started = Instant::now();
            let mut think_tokens: u32 = 0;
            let mut answer_tokens: u32 = 0;
            let mut think_elapsed_ms: u64 = 0;
            let mut step_answer = String::new();
            let mut step_thinking = String::new();
            let mut step_tool_calls: Vec<OllamaToolCall> = Vec::new();
            let mut last_done_reason: Option<String> = None;
            let mut stream_err: Option<String> = None;

            loop {
                tokio::select! {
                    maybe_chunk = rx.recv() => {
                        match maybe_chunk {
                            Some(Ok(chunk)) => {
                                if let Some(td) = chunk.thinking_delta {
                                    self.set_lifecycle(AgentLifecycleState::StreamingThinking).await;
                                    think_tokens += (td.len() as u32 / 4).max(1);
                                    think_elapsed_ms = started.elapsed().as_millis() as u64;
                                    if let Some(t) = &mut self.active_turn {
                                        t.partial_thinking.push_str(&td);
                                    }
                                    step_thinking.push_str(&td);
                                    let secs = started.elapsed().as_secs_f32().max(0.1);
                                    let tps = (think_tokens + answer_tokens) as f32 / secs;
                                    self.live_metrics
                                        .tokens_per_sec_x100
                                        .store((tps * 100.0) as u64, Ordering::Relaxed);
                                    self.live_metrics
                                        .ctx_used
                                        .store(think_tokens + answer_tokens, Ordering::Relaxed);
                                    let _ = self.event_tx.send(EngineEvent::ThinkingDelta {
                                        elapsed_ms: think_elapsed_ms,
                                        token_count: think_tokens,
                                        delta: td,
                                    }).await;
                                }
                                if let Some(cd) = chunk.content_delta {
                                    self.set_lifecycle(AgentLifecycleState::StreamingAnswer).await;
                                    answer_tokens += (cd.len() as u32 / 4).max(1);
                                    step_answer.push_str(&cd);
                                    if let Some(t) = &mut self.active_turn {
                                        t.partial_response.push_str(&cd);
                                    }
                                    let secs = started.elapsed().as_secs_f32().max(0.1);
                                    let tps = (think_tokens + answer_tokens) as f32 / secs;
                                    self.live_metrics
                                        .tokens_per_sec_x100
                                        .store((tps * 100.0) as u64, Ordering::Relaxed);
                                    self.live_metrics
                                        .ctx_used
                                        .store(think_tokens + answer_tokens, Ordering::Relaxed);
                                    let _ = self.event_tx.send(EngineEvent::FormattedStreamDelta(
                                        FormattedDelta::PlainText(cd),
                                    )).await;
                                }
                                if !chunk.tool_calls.is_empty() {
                                    step_tool_calls.extend(chunk.tool_calls);
                                }
                                if chunk.done_reason.is_some() {
                                    last_done_reason = chunk.done_reason;
                                }
                                if chunk.done {
                                    break;
                                }
                            }
                            Some(Err(e)) => {
                                let err_str = e.to_string();
                                self.emit_log("WARN", "LLM", &err_str).await;
                                stream_err = Some(err_str);
                                break;
                            }
                            None => break,
                        }
                    }
                    Some(cmd) = cmd_rx.recv() => {
                        if let UiCommand::PauseForBreak { unload_model_immediately } = cmd {
                            self.live_metrics.is_llm_busy.store(false, Ordering::Relaxed);
                            self.execute_pause(unload_model_immediately, "user_click").await;
                            return;
                        }
                    }
                }
            }

            if let Some(err) = stream_err {
                let notice = format!("\n\n[⚠ Stream terputus di tengah jalan: {err}]");
                let _ = self
                    .event_tx
                    .send(EngineEvent::FormattedStreamDelta(FormattedDelta::PlainText(
                        notice.clone(),
                    )))
                    .await;
                step_answer.push_str(&notice);
            }

            // Thinking-mode automatic skill discovery
            if !step_thinking.trim().is_empty() {
                let cur_active = self
                    .active_turn
                    .as_ref()
                    .map(|t| t.active_skills.clone())
                    .unwrap_or_default();
                let discovered = self.router.route_from_thinking(&step_thinking, &cur_active, 1);
                for skill in discovered {
                    if let Some(t) = &mut self.active_turn {
                        if !t.active_skills.iter().any(|s| s == &skill.id) {
                            t.active_skills.push(skill.id.clone());
                        }
                    }
                    history.push(PromptMessage::system(format!(
                        "[AUTO_LOADED_SKILL_FROM_THINKING:{}]\n{}",
                        skill.id,
                        skill.raw_body.trim()
                    )));
                    self.emit_toast(
                        "INFO",
                        &format!("Skill auto-loaded dari Thinking: {}", skill.id),
                    )
                    .await;
                }
            }

            if step_tool_calls.is_empty() {
                step_tool_calls = extract_fallback_tool_calls(&step_answer);
            }

            if step_tool_calls.is_empty() {
                full_turn_answer = append_continuation(&full_turn_answer, &step_answer);
                if last_done_reason.as_deref() == Some("length") && auto_continues < 1 {
                    auto_continues += 1;
                    self.emit_log("INFO", "LLM", "done_reason=length — auto-continuing response")
                        .await;
                    history.push(PromptMessage::assistant(&step_answer));
                    history.push(PromptMessage::user(
                        "Lanjutkan jawabanmu tepat dari kata terakhir tanpa mengulang.",
                    ));
                    continue;
                }

                let _ = self
                    .event_tx
                    .send(EngineEvent::ProcessingStage {
                        block: 3,
                        total_blocks: 3,
                        label: "Block 3/3: Sintesis & Verifikasi".to_string(),
                    })
                    .await;

                let (actual_skills, full_thinking) = self
                    .active_turn
                    .as_ref()
                    .map(|t| (t.active_skills.clone(), t.partial_thinking.clone()))
                    .unwrap_or_default();
                let audit = SkillAuditVerifier::verify(&full_turn_answer, &actual_skills);
                let audit_match = audit.status == AuditStatus::Verified;
                let audit_status_str = match audit.status {
                    AuditStatus::Verified => "Verified",
                    AuditStatus::Mismatch => "Mismatch",
                    AuditStatus::MissingHeader => "MissingHeader",
                };
                for s in &actual_skills {
                    let _ = self.memory.record_skill_invocation(s, true, audit_match);
                }
                let _ = self.memory.save_message(
                    &session_id,
                    &StoredMessage {
                        id: 0,
                        role: "assistant".to_string(),
                        raw_content: full_turn_answer.clone(),
                        thinking_content: full_thinking,
                        thinking_duration_ms: think_elapsed_ms,
                        thinking_tokens: think_tokens,
                        reported_skills: audit.reported_by_llm.join(", "),
                        actual_skills: audit.actual_by_engine.join(", "),
                        audit_status: audit_status_str.to_string(),
                        created_at: now_unix_secs(),
                    },
                );
                let _ = self.event_tx.send(EngineEvent::SkillAuditVerified(audit)).await;
                self.emit_sessions_updated().await;
                break;
            }

            let _ = self
                .event_tx
                .send(EngineEvent::ProcessingStage {
                    block: 2,
                    total_blocks: 3,
                    label: "Block 2/3: Eksekusi Terarah".to_string(),
                })
                .await;

            // Stage-boundary pruning: compact older completed tool outputs before adding new step outputs
            history = compact_old_tool_outputs(&history);
            history.push(PromptMessage::assistant(&step_answer));

            for call in step_tool_calls {
                let tool_name = call.function.name.clone();
                let raw_args = call.function.arguments.to_string();
                let args_val = repair_tool_json(&raw_args).unwrap_or(call.function.arguments);
                let norm_args = args_val.to_string();

                let already_done = self
                    .active_turn
                    .as_ref()
                    .map(|t| t.idempotency.is_already_executed(&tool_name, &norm_args))
                    .unwrap_or(false);
                if already_done {
                    history.push(PromptMessage::tool(
                        format!("[IDEMPOTENCY_SKIP] Tool '{tool_name}' already succeeded."),
                        true,
                    ));
                    continue;
                }

                self.set_lifecycle(AgentLifecycleState::ExecutingTool).await;
                let result = self
                    .execute_single_tool(&session_id, turn_id, &tool_name, &args_val, cmd_rx)
                    .await;

                match result {
                    Ok(output) => {
                        let summary: String = output.chars().take(120).collect();
                        if let Some(t) = &mut self.active_turn {
                            t.idempotency
                                .record_execution(&tool_name, &norm_args, &summary, true);
                        }
                        if let Some((prev_tool, prev_err)) = had_tool_error.take() {
                            let fix_line = format!(
                                "Recovered from {prev_tool} error by succeeding with {tool_name}."
                            );
                            if route.active_skills.is_empty() {
                                let _ = self.memory.record_skill_correction(
                                    "direct",
                                    &format!("{prev_tool}: {prev_err}"),
                                    &fix_line,
                                );
                            } else {
                                for skill_id in &route.active_skills {
                                    let _ = self.memory.record_skill_correction(
                                        skill_id,
                                        &format!("{prev_tool}: {prev_err}"),
                                        &fix_line,
                                    );
                                }
                            }
                        }
                        let _ = self
                            .event_tx
                            .send(EngineEvent::ToolActivity {
                                tool_name: tool_name.clone(),
                                summary,
                                success: true,
                            })
                            .await;
                        history.push(PromptMessage::tool(output, true));
                    }
                    Err(err_msg) => {
                        let short_err: String = err_msg.chars().take(120).collect();
                        had_tool_error = Some((tool_name.clone(), short_err.clone()));
                        let _ = self
                            .event_tx
                            .send(EngineEvent::ToolActivity {
                                tool_name: tool_name.clone(),
                                summary: short_err,
                                success: false,
                            })
                            .await;
                        let tripped = self.active_turn.as_mut().and_then(|t| {
                            t.loop_breaker
                                .record_failure(&tool_name, &norm_args, &err_msg)
                        });
                        if let Some(hash) = tripped {
                            self.emit_log(
                                "WARN",
                                "GUARD",
                                &format!(
                                    "Loop Breaker aktif (hash={hash}) — meminta arahan {}",
                                    self.user_name
                                ),
                            )
                            .await;
                            self.live_metrics.is_llm_busy.store(false, Ordering::Relaxed);
                            self.active_turn = None;
                            self.set_lifecycle(AgentLifecycleState::Idle).await;
                            return;
                        }
                        history.push(PromptMessage::tool(format!("[TOOL_ERROR] {err_msg}"), true));
                    }
                }
            }
        }

        self.live_metrics.is_llm_busy.store(false, Ordering::Relaxed);
        self.active_turn = None;
        self.set_lifecycle(AgentLifecycleState::Idle).await;
    }

    async fn execute_single_tool(
        &mut self,
        session_id: &str,
        turn_id: i64,
        tool_name: &str,
        args: &serde_json::Value,
        cmd_rx: &mut mpsc::Receiver<UiCommand>,
    ) -> Result<String, String> {
        match tool_name {
            "list_dir" => {
                let raw = args["path"].as_str().unwrap_or(".");
                let dir = self.resolve_ws_path(raw);
                let depth = args["max_depth"].as_u64().map(|d| d as usize);
                list_dir(&dir, depth)
                    .map(|res| serde_json::to_string_pretty(&res).unwrap_or_default())
                    .map_err(|e| e.to_string())
            }
            "read_range" => {
                let path = self.resolve_ws_path(args["path"].as_str().unwrap_or(""));
                let start = args["start_line"].as_u64().unwrap_or(1) as usize;
                let end = args["end_line"].as_u64().unwrap_or(120) as usize;
                let decision = self
                    .safety_gate
                    .classify(ToolRiskInput::ReadRange { path: &path });
                if decision.level == RiskLevel::Blocked {
                    return Err(decision.reason);
                }
                read_range(&path, start, end)
                    .map(|r| r.numbered_text)
                    .map_err(|e| e.to_string())
            }
            "outline_file" => {
                let path = self.resolve_ws_path(args["path"].as_str().unwrap_or(""));
                let decision = self
                    .safety_gate
                    .classify(ToolRiskInput::OutlineFile { path: &path });
                if decision.level == RiskLevel::Blocked {
                    return Err(decision.reason);
                }
                outline_file(&path)
                    .map(|syms| format_outline(&syms))
                    .map_err(|e| e.to_string())
            }
            "search_code" => {
                let query = args["query"].as_str().unwrap_or("");
                let opts = SearchOptions {
                    case_insensitive: args["case_insensitive"].as_bool().unwrap_or(false),
                    max_results: args["max_results"].as_u64().unwrap_or(50) as usize,
                    extension_filter: args["extension"].as_str().map(|s| s.to_string()),
                };
                search_code(&self.config.workspace_root, query, &opts)
                    .map(|res| serde_json::to_string_pretty(&res).unwrap_or_default())
                    .map_err(|e| e.to_string())
            }
            "web_fetch_tier1" | "http_inspect" => {
                let method = args["method"].as_str().unwrap_or("GET");
                let url = args["url"].as_str().unwrap_or("");
                let decision = self
                    .safety_gate
                    .classify(ToolRiskInput::WebFetchTier1 { method });
                if decision.level == RiskLevel::ConfirmRequired
                    && !self
                        .request_approval("web_fetch_tier1", url, method, &decision.reason, cmd_rx)
                        .await
                {
                    return Err("User denied web_fetch_tier1".to_string());
                }
                self.web_client
                    .fetch(method, url)
                    .await
                    .map(|r| serde_json::to_string_pretty(&r).unwrap_or_default())
                    .map_err(|e| e.to_string())
            }
            "apply_patch" => {
                let path = self.resolve_ws_path(args["path"].as_str().unwrap_or(""));
                let content = args["content"].as_str().unwrap_or("");
                let changed_lines = content.lines().count();
                let decision = self.safety_gate.classify(ToolRiskInput::ApplyPatch {
                    path: &path,
                    changed_lines,
                });
                match decision.level {
                    RiskLevel::Blocked => return Err(decision.reason),
                    RiskLevel::ConfirmRequired => {
                        if !self
                            .request_approval(
                                "apply_patch",
                                &format!("Write {} ({changed_lines} lines)", path.display()),
                                content,
                                &decision.reason,
                                cmd_rx,
                            )
                            .await
                        {
                            return Err("User denied apply_patch".to_string());
                        }
                    }
                    RiskLevel::Safe => {}
                }
                let _write_guard = self.lifecycle.barrier().begin_write();
                let adapter = MemoryUndoAdapter(&self.memory);
                apply_patch_atomic(&adapter, session_id, turn_id, &path, content.as_bytes())
                    .map(|_| format!("Patched {} ({changed_lines} lines)", path.display()))
                    .map_err(|e| e.to_string())
            }
            "shell_exec" | "run_powershell" => {
                let cmd_str = args["command"].as_str().unwrap_or("");
                let decision = self
                    .safety_gate
                    .classify(ToolRiskInput::ShellCommand { command: cmd_str });
                let approved = match decision.level {
                    RiskLevel::Blocked => return Err(decision.reason),
                    RiskLevel::ConfirmRequired => {
                        self.request_approval(
                            "run_powershell",
                            cmd_str,
                            cmd_str,
                            &decision.reason,
                            cmd_rx,
                        )
                        .await
                    }
                    RiskLevel::Safe => true,
                };
                if !approved {
                    return Err("User denied shell command".to_string());
                }
                run_guarded_command(
                    &self.safety_gate,
                    cmd_str,
                    Some(&self.config.workspace_root),
                    approved,
                    60,
                )
                .await
                .map(|r| {
                    format!(
                        "exit={}\nstdout:\n{}\nstderr:\n{}",
                        r.exit_code, r.stdout.text, r.stderr.text
                    )
                })
                .map_err(|e| e.to_string())
            }
            "activate_skill" => {
                let skill_id = args["skill_id"].as_str().unwrap_or("");
                let cur = self
                    .active_turn
                    .as_ref()
                    .map(|t| t.active_skills.clone())
                    .unwrap_or_default();
                let (next_skills, next_tools) = self
                    .router
                    .activate_skill(&cur, skill_id, &self.availability)
                    .map_err(|e| e.to_string())?;
                if let Some(t) = &mut self.active_turn {
                    t.active_skills = next_skills.clone();
                }
                Ok(format!(
                    "Activated '{skill_id}'. Active skills: {:?}. Allowed tools: {:?}",
                    next_skills, next_tools
                ))
            }
            "load_skill" => {
                let skill_id = args["skill_id"].as_str().unwrap_or("").trim();
                if let Some(manifest) = self.router.get_skill(skill_id).cloned() {
                    if let Some(t) = &mut self.active_turn {
                        if !t.active_skills.iter().any(|s| s == &manifest.id) {
                            t.active_skills.push(manifest.id.clone());
                        }
                    }
                    self.emit_toast(
                        "INFO",
                        &format!("Skill dimuat on-demand: {}", manifest.id),
                    )
                    .await;
                    Ok(format!(
                        "[LOADED_SKILL:{}]\n{}",
                        manifest.id,
                        manifest.raw_body.trim()
                    ))
                } else {
                    let valid: Vec<String> =
                        self.router.manifests().map(|m| m.id.clone()).collect();
                    Err(format!(
                        "Skill '{skill_id}' tidak ditemukan. Skill valid: {}",
                        valid.join(", ")
                    ))
                }
            }
            "live_docs_lookup" => {
                let query = args["query"].as_str().unwrap_or("");
                let lib_hint = args["library_hint"].as_str();
                let cache_key = format!(
                    "live_docs:{}:{}",
                    lib_hint.unwrap_or(""),
                    query.trim().to_ascii_lowercase()
                );
                if let Ok(Some(cached)) = self.memory.get_docs_cache(&cache_key) {
                    return Ok(cached.content_summary);
                }
                let result = fetch_live_docs(query, lib_hint).await?;
                let _ = self.memory.put_docs_cache(&cache_key, &result, Some(86_400));
                Ok(result)
            }
            "sec_audit_scan" => {
                let target = args["subpath"].as_str();
                scan_workspace_security(&self.config.workspace_root, target)
            }
            "dependency_audit" => run_dependency_audit(&self.config.workspace_root),
            "memory_graph" => {
                let sym = args["symbol"].as_str();
                query_memory_graph(&self.config.workspace_root, sym)
            }
            "test_runner" => {
                let filter = args["filter"].as_str();
                run_project_tests(&self.config.workspace_root, filter).await
            }
            "perf_check" => {
                let target = args["subpath"].as_str();
                run_perf_check(&self.config.workspace_root, target)
            }
            other => Err(format!("Unknown tool '{other}'")),
        }
    }

    async fn request_approval(
        &mut self,
        tool_name: &str,
        summary: &str,
        command_or_diff: &str,
        reason: &str,
        cmd_rx: &mut mpsc::Receiver<UiCommand>,
    ) -> bool {
        let call_id = format!("call-{}", now_unix_secs());
        self.set_lifecycle(AgentLifecycleState::AwaitingApproval).await;
        let _ = self
            .event_tx
            .send(EngineEvent::ToolApprovalRequested(ToolApprovalCard {
                call_id: call_id.clone(),
                tool_name: tool_name.to_string(),
                summary: summary.to_string(),
                command_or_diff: command_or_diff.to_string(),
                reason: reason.to_string(),
            }))
            .await;

        while let Some(cmd) = cmd_rx.recv().await {
            match cmd {
                UiCommand::ApproveTool {
                    call_id: cid,
                    approved,
                } if cid == call_id => {
                    return approved;
                }
                UiCommand::PauseForBreak {
                    unload_model_immediately,
                } => {
                    self.execute_pause(unload_model_immediately, "user_click")
                        .await;
                    return false;
                }
                _ => {}
            }
        }
        false
    }

    fn resolve_ws_path(&self, raw: &str) -> PathBuf {
        let p = Path::new(raw);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.config.workspace_root.join(p)
        }
    }

    async fn set_lifecycle(&mut self, state: AgentLifecycleState) {
        if self.lifecycle.state() == state {
            return;
        }
        self.lifecycle.transition(state);
        let _ = self
            .event_tx
            .send(EngineEvent::LifecycleChanged(state))
            .await;
    }

    async fn emit_log(&self, level: &str, tag: &str, message: &str) {
        let _ = self
            .event_tx
            .send(EngineEvent::LogAppended(StructuredLogEntry {
                timestamp: now_unix_secs().to_string(),
                level: level.to_string(),
                tag: tag.to_string(),
                message: message.to_string(),
            }))
            .await;
    }

    async fn emit_toast(&self, level: &str, message: &str) {
        let _ = self
            .event_tx
            .send(EngineEvent::ToastNotice {
                level: level.to_string(),
                message: message.to_string(),
            })
            .await;
    }

    async fn emit_sessions_updated(&self) {
        let sessions = self
            .memory
            .list_sessions_with_sizes()
            .unwrap_or_default()
            .into_iter()
            .map(|s| SessionRosterEntry {
                id: s.id,
                title: s.title,
                workspace_path: s.workspace_path,
                message_count: s.message_count,
                size_bytes: s.size_bytes,
                updated_at: s.updated_at,
            })
            .collect();
        let total_size_bytes = self.memory.total_sessions_size_bytes().unwrap_or(0);
        let _ = self
            .event_tx
            .send(EngineEvent::SessionsUpdated {
                sessions,
                active_session_id: self.active_session_id.clone(),
                total_size_bytes,
            })
            .await;
    }
}

fn parse_provider(raw: &str) -> LocalProvider {
    match raw.trim().to_ascii_lowercase().as_str() {
        "ollama" => LocalProvider::Ollama,
        "lmstudio" | "lm_studio" | "lm studio" => LocalProvider::LmStudio,
        "llamacpp" | "llama_cpp" | "llama.cpp" => LocalProvider::LlamaCpp,
        _ => LocalProvider::Custom,
    }
}

/// Detects Indonesian/English user correction intent for live episodic learning.
pub fn detect_user_correction(prompt: &str) -> Option<&'static str> {
    let lower = prompt.to_ascii_lowercase();
    const MARKERS: &[&str] = &[
        "jangan pakai",
        "jangan gunakan",
        "bukan itu",
        "salah,",
        "seharusnya",
        "don't use",
        "stop using",
    ];
    if let Some(&m) = MARKERS.iter().find(|m| lower.contains(**m)) {
        return Some(m);
    }
    if lower.contains("use ") && lower.contains(" instead") {
        return Some("use instead");
    }
    None
}

/// Appends an auto-continue answer chunk cleanly onto the accumulated full turn answer.
pub fn append_continuation(accumulated: &str, chunk: &str) -> String {
    if accumulated.is_empty() {
        chunk.to_string()
    } else if chunk.is_empty() {
        accumulated.to_string()
    } else {
        format!("{accumulated}{chunk}")
    }
}

/// Zero-Tool Fast Path: skip sending tool JSON schemas for pure conversational/explanation
/// prompts when no skills were routed and no workspace/action keywords appear.
pub fn is_conversational_fast_path(prompt: &str, active_skills: &[String]) -> bool {
    if !active_skills.is_empty() {
        return false;
    }
    let lower = prompt.to_ascii_lowercase();
    const ACTION_KEYWORDS: &[&str] = &[
        "file", "folder", "workspace", "kode", "code", "bug", "error", "git", "test", "audit",
        "cari", "cek", "buat", "edit", "ubah", "hapus", "run", "jalank", "http", "url", ".rs",
        ".py", ".js", ".ts", "src/", "crates/",
    ];
    !ACTION_KEYWORDS.iter().any(|kw| lower.contains(kw))
}

/// Build OpenAI-compatible Ollama function tool schemas for up to 6 active tools per turn.
pub fn build_tool_schemas(allowed_tools: &[String]) -> Vec<serde_json::Value> {
    build_tool_schemas_with_limit(allowed_tools, 6)
}

/// Build OpenAI-compatible Ollama function tool schemas capped to `max_tools` per turn.
pub fn build_tool_schemas_with_limit(
    allowed_tools: &[String],
    max_tools: usize,
) -> Vec<serde_json::Value> {
    let cap = max_tools.max(1);
    let mut names: Vec<String> = Vec::new();
    for t in allowed_tools {
        if !names.contains(t) {
            names.push(t.clone());
        }
    }
    for core in ["list_dir", "run_powershell", "live_docs_lookup", "sec_audit_scan"] {
        if names.len() < cap && !names.iter().any(|n| n == core) {
            names.push(core.to_string());
        }
    }
    names.truncate(cap);

    names
        .iter()
        .filter_map(|name| tool_schema_for(name))
        .collect()
}

fn tool_schema_for(name: &str) -> Option<serde_json::Value> {
    let (desc, params) = match name {
        "list_dir" => (
            "List files and directories inside the workspace (respecting .gitignore, max 100 entries).",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Relative or absolute directory path" },
                    "max_depth": { "type": "integer", "description": "Max directory depth (default 2)" }
                },
                "required": ["path"]
            }),
        ),
        "read_range" => (
            "Read up to 120 lines of a file with explicit line numbers.",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "start_line": { "type": "integer" },
                    "end_line": { "type": "integer" }
                },
                "required": ["path", "start_line", "end_line"]
            }),
        ),
        "outline_file" => (
            "Extract structural symbols (functions, structs, classes) and line ranges from a source file.",
            serde_json::json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
        ),
        "apply_patch" => (
            "Atomically write updated content to a file inside the workspace with 1-click Undo snapshot.",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
        ),
        "search_code" => (
            "Search workspace files with regex respecting .gitignore.",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "case_insensitive": { "type": "boolean" },
                    "extension": { "type": "string" }
                },
                "required": ["query"]
            }),
        ),
        "run_powershell" | "shell_exec" => (
            "Run a PowerShell or CLI command in the workspace (guarded by SafetyGate).",
            serde_json::json!({
                "type": "object",
                "properties": { "command": { "type": "string" } },
                "required": ["command"]
            }),
        ),
        "web_fetch_tier1" | "http_inspect" => (
            "Fetch a URL via lightweight built-in HTTP GET/HEAD and inspect headers/JSON/text.",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "method": { "type": "string", "enum": ["GET", "HEAD"] },
                    "url": { "type": "string" }
                },
                "required": ["method", "url"]
            }),
        ),
        "activate_skill" => (
            "Activate an additional Micro-SKILL from the 9-skill catalog.",
            serde_json::json!({
                "type": "object",
                "properties": { "skill_id": { "type": "string" } },
                "required": ["skill_id"]
            }),
        ),
        "load_skill" => (
            "Load full Micro-SKILL instructions on-demand from [SKILL_CATALOG] when needed during thinking.",
            serde_json::json!({
                "type": "object",
                "properties": { "skill_id": { "type": "string" } },
                "required": ["skill_id"]
            }),
        ),
        "live_docs_lookup" => (
            "Fetch up-to-date library/crate/package documentation via pure-Rust Context7/docs.rs/npm lookup (cached 24h).",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "library_hint": { "type": "string" }
                },
                "required": ["query"]
            }),
        ),
        "sec_audit_scan" => (
            "Run pure-Rust OWASP/CWE static security scan across the workspace (secrets, SQLi, eval/exec, XSS, weak crypto, insecure TLS).",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "subpath": { "type": "string", "description": "Optional relative file or subfolder to scan" }
                }
            }),
        ),
        "dependency_audit" => (
            "Audit direct dependencies, unpinned/wildcard versions, and license metadata in Cargo.toml, package.json, requirements.txt, pyproject.toml, or go.mod.",
            serde_json::json!({
                "type": "object",
                "properties": {}
            }),
        ),
        "memory_graph" => (
            "Map cross-file imports or find which files reference a symbol across the workspace.",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "symbol": { "type": "string", "description": "Optional symbol name to locate references" }
                }
            }),
        ),
        "test_runner" => (
            "Auto-detect and run the project's test runner (cargo test, npm test, pytest, go test) with optional filter.",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "filter": { "type": "string", "description": "Optional test name/pattern filter" }
                }
            }),
        ),
        "perf_check" => (
            "Scan source files for nested loops, .clone()/Regex::new in loops, N+1 SQL queries, and sync I/O in async functions.",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "subpath": { "type": "string", "description": "Optional relative file or subfolder to scan" }
                }
            }),
        ),
        _ => return None,
    };

    Some(serde_json::json!({
        "type": "function",
        "function": {
            "name": name,
            "description": desc,
            "parameters": params
        }
    }))
}

fn is_known_tool(name: &str) -> bool {
    matches!(
        name,
        "list_dir"
            | "read_range"
            | "outline_file"
            | "apply_patch"
            | "search_code"
            | "run_powershell"
            | "shell_exec"
            | "web_fetch_tier1"
            | "http_inspect"
            | "activate_skill"
            | "load_skill"
            | "live_docs_lookup"
            | "sec_audit_scan"
            | "dependency_audit"
            | "memory_graph"
            | "test_runner"
            | "perf_check"
    )
}

/// Fallback JSON tool-call parser when a local 9B/12B model emits `<tool_call>` tags
/// or fenced JSON tool calls in text instead of native `message.tool_calls`.
pub fn extract_fallback_tool_calls(text: &str) -> Vec<OllamaToolCall> {
    let trimmed = text.trim();
    if trimmed.is_empty() || (!trimmed.contains('{') && !trimmed.contains('[')) {
        return Vec::new();
    }

    let mut candidates = extract_tool_call_blocks(trimmed);
    if candidates.is_empty() {
        candidates.push(trimmed.to_string());
    }

    let mut calls = Vec::new();
    for candidate in candidates {
        let Ok(val) = repair_tool_json(&candidate) else {
            continue;
        };

        let items = match val {
            serde_json::Value::Array(arr) => arr,
            obj @ serde_json::Value::Object(_) => vec![obj],
            _ => continue,
        };

        for item in items {
            if let Some(func) = item.get("function") {
                if let Some(name) = func.get("name").and_then(|v| v.as_str()) {
                    if is_known_tool(name) {
                        let args = func
                            .get("arguments")
                            .cloned()
                            .unwrap_or_else(|| serde_json::json!({}));
                        calls.push(OllamaToolCall {
                            function: OllamaToolFunction {
                                name: name.to_string(),
                                arguments: args,
                            },
                        });
                    }
                }
            } else if let Some(name) = item
                .get("tool")
                .or_else(|| item.get("name"))
                .and_then(|v| v.as_str())
            {
                if is_known_tool(name) {
                    let args = item
                        .get("arguments")
                        .or_else(|| item.get("args"))
                        .cloned()
                        .unwrap_or_else(|| serde_json::json!({}));
                    calls.push(OllamaToolCall {
                        function: OllamaToolFunction {
                            name: name.to_string(),
                            arguments: args,
                        },
                    });
                }
            }
        }
    }
    calls
}

fn map_health_level(level: GuardHealthLevel) -> HealthLevel {
    match level {
        GuardHealthLevel::Normal => HealthLevel::Normal,
        GuardHealthLevel::Advisory => HealthLevel::Advisory,
        GuardHealthLevel::BreakRecommended => HealthLevel::BreakRecommended,
    }
}

fn map_temp_source(src: GuardTempSource) -> crate::events::TempSource {
    match src {
        GuardTempSource::WmiAcpi => crate::events::TempSource::WmiAcpi,
        GuardTempSource::LibreHardwareMonitor => crate::events::TempSource::LibreHardwareMonitor,
        GuardTempSource::LoadClockProxy => crate::events::TempSource::LoadClockProxy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn engine_initializes_and_blocks_critical_os_tool_calls() {
        let mem = Arc::new(MemoryStore::open_in_memory().unwrap());
        let (tx, _rx) = mpsc::channel(16);
        let cfg = AgentConfig {
            skills_dir: PathBuf::from("nonexistent_skills_dir_for_fallback_test"),
            ..Default::default()
        };
        let mut engine = AgentEngine::new(cfg, mem, tx).unwrap();
        assert!(engine.router.manifests().count() >= 19);
        let (_cmd_tx, mut cmd_rx) = mpsc::channel(4);

        // Verify load_skill returns manifest body and records active skill
        engine.active_turn = Some(ActiveTurnState {
            session_id: "sess-1".to_string(),
            turn_id: 1,
            cancel: CancellationToken::new(),
            partial_thinking: String::new(),
            partial_response: String::new(),
            active_skills: Vec::new(),
            idempotency: IdempotencyGuard::default(),
            loop_breaker: LoopBreaker::default(),
        });
        let loaded = engine
            .execute_single_tool(
                "sess-1",
                1,
                "load_skill",
                &serde_json::json!({ "skill_id": "playwright-browser" }),
                &mut cmd_rx,
            )
            .await
            .unwrap();
        assert!(loaded.contains("[LOADED_SKILL:playwright-browser]"));
        assert!(engine
            .active_turn
            .as_ref()
            .unwrap()
            .active_skills
            .contains(&"playwright-browser".to_string()));

        // Verify route_from_thinking auto-discovers a skill from thinking text
        let auto_found = engine.router.route_from_thinking(
            "I should use python-uv-ruff to lint this script",
            &[],
            1,
        );
        assert_eq!(auto_found.len(), 1);
        assert_eq!(auto_found[0].id, "python-uv-ruff");

        let err = engine
            .execute_single_tool(
                "sess-1",
                1,
                "shell_exec",
                &serde_json::json!({ "command": r"reg delete HKLM\Test" }),
                &mut cmd_rx,
            )
            .await
            .unwrap_err();
        assert!(err.contains("HKLM"));
    }

    #[test]
    fn builds_pruned_tool_schemas_and_parses_fallback_tool_json() {
        let schemas = build_tool_schemas(&[
            "read_range".to_string(),
            "apply_patch".to_string(),
            "search_code".to_string(),
            "activate_skill".to_string(),
        ]);
        assert_eq!(schemas.len(), 6);
        assert!(schemas.iter().any(|s| s["function"]["name"] == "list_dir"));
        assert!(schemas
            .iter()
            .any(|s| s["function"]["name"] == "run_powershell"));

        let fenced = "```json\n{\"tool\": \"list_dir\", \"arguments\": {\"path\": \".\"}}\n```";
        let calls = extract_fallback_tool_calls(fenced);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].function.name, "list_dir");
        assert_eq!(calls[0].function.arguments["path"], ".");

        let tagged = "Siap, aku cek dulu.\n<tool_call>\n{\"name\": \"sec_audit_scan\", \"arguments\": {\"subpath\": \"src\"}}\n</tool_call>";
        let tag_calls = extract_fallback_tool_calls(tagged);
        assert_eq!(tag_calls.len(), 1);
        assert_eq!(tag_calls[0].function.name, "sec_audit_scan");
        assert_eq!(tag_calls[0].function.arguments["subpath"], "src");

        let capped = build_tool_schemas_with_limit(
            &[
                "read_range".to_string(),
                "apply_patch".to_string(),
                "search_code".to_string(),
                "activate_skill".to_string(),
                "list_dir".to_string(),
                "run_powershell".to_string(),
            ],
            4,
        );
        assert_eq!(capped.len(), 4);
    }

    #[test]
    fn conversational_fast_path_skips_tools_only_for_pure_chat() {
        assert!(is_conversational_fast_path("hai", &[]));
        assert!(is_conversational_fast_path("jelaskan mutex", &[]));
        assert!(!is_conversational_fast_path("cek struktur workspace", &[]));
        assert!(!is_conversational_fast_path("edit src/main.rs", &[]));
        assert!(!is_conversational_fast_path("hai", &["sec-audit".to_string()]));
    }

    #[test]
    fn detects_user_corrections_and_preserves_auto_continue_answer() {
        assert!(detect_user_correction("Jangan pakai unwrap di production").is_some());
        assert!(detect_user_correction("Use tracing instead of println").is_some());
        assert!(detect_user_correction("don't use raw sql").is_some());
        assert!(detect_user_correction("jelaskan apa itu ownership").is_none());

        let part1 = "SKILL YANG DIPAKAI: Tidak Ada (Direct)\n\nBagian pertama ";
        let part2 = "dan bagian kedua.";
        let combined = append_continuation(part1, part2);
        let audit = SkillAuditVerifier::verify(&combined, &[]);
        assert_eq!(audit.status, AuditStatus::Verified);
        assert!(combined.contains("Bagian pertama dan bagian kedua."));
    }
}
