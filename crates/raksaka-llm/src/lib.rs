//! Ollama HTTP/SSE client, vision capability pipeline, JSON repair, and env checker.

pub mod env_checker;
pub mod json_repair;
pub mod ollama_client;
pub mod vision;

pub use env_checker::{EnvCheckItem, EnvCheckReport, EnvChecker};
pub use json_repair::{repair_and_validate_args, repair_tool_json, JsonRepairError};
pub use ollama_client::{
    ChatMessage, ChatOptions, ChatRequest, ChatResponse, ChatStreamChunk, CreateModelRequest,
    CreateModelResponse, LlmError, ModelTag, OllamaClient, OllamaToolCall, OllamaToolFunction,
    RunningModel, ShowModelResponse, ThinkTagSplitter,
};
pub use vision::{
    prepare_image_for_model, prepare_image_from_path, ModelVisionInfo, PreparedVisionImage,
    VisionCapabilityCache, VisionPrepareError,
};
