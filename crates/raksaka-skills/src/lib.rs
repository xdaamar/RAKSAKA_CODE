//! Brain baker, Micro-SKILL.md parser, hybrid deterministic + BM25 router, and CLI probe.

pub mod baker;
pub mod cli_installer;
pub mod cli_probe;
pub mod github_installer;
pub mod manifest;
pub mod router;

pub use baker::{
    calibrate_brain, calibrated_model_slug, compute_rules_sha256, load_builtin_core_prompt,
    run_training_pipeline, verify_concise_structured_response, verify_smoke_response,
    verify_tool_json_response, BakerError, CalibrationConfig, CalibrationReport,
    ProCalibrationProfile, SmokeCheckResult, DEFAULT_BAKED_MODEL, DEFAULT_BASE_MODEL,
};
pub use cli_installer::{repair_missing_clis, CliRepairResult};
pub use cli_probe::{
    probe_all_clis, probe_binary, probe_skills_availability, raksaka_bin_dir, CliProbeReport,
    CliToolStatus, SkillAvailabilityInfo,
};
pub use github_installer::{
    install_skill_from_github, load_all_skills, load_all_skills_with_user_dir,
    resolve_github_candidate_urls, synthesize_skill_from_readme, user_skills_dir,
};
pub use manifest::{
    estimate_tokens, load_embedded_default_skills, load_skills_from_dir, parse_skill_md,
    ManifestError, SkillManifest, SkillTriggers, MAX_SKILL_TOKENS,
};
pub use router::{
    RouteDecision, RouterError, SkillMatchScore, SkillRouter, CORE_TOOLS, MAX_ACTIVE_SKILLS,
    MAX_TOOLS_PER_TURN, ROUTE_SCORE_THRESHOLD,
};
