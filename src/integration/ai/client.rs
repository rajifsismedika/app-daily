use crate::integration::ai::dto::{AiConfigDto, ChatCompletionResponse, ChatMessage, ChatOpts};
use laravel::Result;

/// Trait for AI clients (OpenAI-compatible APIs).
#[async_trait::async_trait]
pub trait AiClient: Send + Sync {
    /// List available models from the AI provider.
    async fn list_models(&self, cfg: &AiConfigDto) -> Result<Vec<String>>;

    /// Send a chat completion request.
    async fn chat(&self, cfg: &AiConfigDto, messages: &[ChatMessage], opts: ChatOpts)
    -> Result<ChatCompletionResponse>;
}
