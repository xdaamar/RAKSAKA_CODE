//! Ollama HTTP/SSE client, vision capability pipeline, JSON repair, and env checker.

pub mod discovery;
pub mod env_checker;
pub mod json_repair;
pub mod ollama_client;
pub mod vision;

pub use discovery::{
    build_model_profile, build_model_profile_with_cores, compute_optimal_num_ctx,
    discover_from_endpoints, discover_local_models, estimate_ram_fit, exact_kv_bytes_per_token,
    infer_model_tier, parse_kv_architecture, DiscoveredModel, DiscoveryReport, KvArchitecture,
    LocalProvider, ModelProfile, ModelTier, RamFitLevel,
};
pub use env_checker::{apply_ollama_env_optimization, EnvCheckItem, EnvCheckReport, EnvChecker};
pub use json_repair::{
    extract_tool_call_blocks, repair_and_validate_args, repair_tool_json, JsonRepairError,
};
pub use ollama_client::{
    chat_once_openai_compat, chat_stream_openai_compat, ChatMessage, ChatOptions, ChatRequest,
    ChatResponse, ChatStreamChunk, CreateModelRequest, CreateModelResponse, LlmError, ModelTag,
    OllamaClient, OllamaToolCall, OllamaToolFunction, RunningModel, ShowModelResponse,
    ThinkTagSplitter,
};
pub use vision::{
    prepare_image_for_model, prepare_image_from_path, ModelVisionInfo, PreparedVisionImage,
    VisionCapabilityCache, VisionPrepareError,
};
