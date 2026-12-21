pub mod client;
pub mod dto;
pub mod http_client;
pub mod parser;
pub mod prompt;

pub use client::AiClient;
pub use dto::{
    AiConfigDto, ChatCompletionResponse, ChatMessage, ChatOpts, JsonSchemaDef, ModelInfo, ModelsResponse, ProposedTask,
    ResponseFormat,
};
pub use http_client::AiHttpClient;
pub use parser::{ProductModuleRef, parse_ai_tasks};
pub use prompt::{MAX_TASKS, SYSTEM_PROMPT_TASK_BUILDER, VALID_PRIORITY_CODES, VALID_SEVERITY_CODES, VALID_TYPE_CODES};
