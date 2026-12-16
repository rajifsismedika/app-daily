use crate::integration::ai::client::AiClient;
use crate::integration::ai::dto::{
    AiConfigDto, ChatCompletionChoice, ChatCompletionRequest, ChatCompletionResponse, ChatCompletionUsage, ChatMessage,
    ChatOpts,
};
use laravel::http::client;
use laravel::{Error, Result};
use std::time::Duration;

const CHAT_TIMEOUT: Duration = Duration::from_secs(120);
const MODELS_TIMEOUT: Duration = Duration::from_secs(20);

/// HTTP client for OpenAI-compatible AI APIs.
pub struct AiHttpClient;

#[async_trait::async_trait]
impl AiClient for AiHttpClient {
    async fn list_models(&self, cfg: &AiConfigDto) -> Result<Vec<String>> {
        let url = format!("{}/models", cfg.base_url.trim_end_matches('/'));

        let response = client::get(&url)
            .header("Authorization", format!("Bearer {}", cfg.api_key))
            .timeout(MODELS_TIMEOUT)
            .send()
            .await
            .map_err(|e| Error::msg(format!("Failed to fetch models: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().into_owned();
            return Err(Error::msg(format!("Models request failed ({status}): {text}")));
        }

        let models_resp: crate::integration::ai::dto::ModelsResponse = response
            .json()
            .map_err(|e| Error::msg(format!("Failed to parse models response: {e}")))?;

        Ok(models_resp.data.into_iter().map(|m| m.id).collect())
    }

    async fn chat(
        &self,
        cfg: &AiConfigDto,
        messages: &[ChatMessage],
        opts: ChatOpts,
    ) -> Result<ChatCompletionResponse> {
        let url = format!("{}/chat/completions", cfg.base_url.trim_end_matches('/'));

        let request = ChatCompletionRequest {
            model: cfg.model.clone(),
            messages: messages.to_vec(),
            temperature: opts.temperature,
            max_tokens: opts.max_tokens,
            response_format: opts.response_format,
            stream: false,
        };

        let response = client::post(&url)
            .header("Authorization", format!("Bearer {}", cfg.api_key))
            .timeout(CHAT_TIMEOUT)
            .json(&request)
            .send()
            .await
            .map_err(|e| Error::msg(format!("Chat request failed: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().into_owned();
            return Err(Error::msg(format!("Chat request failed ({status}): {text}")));
        }

        parse_chat_body(&response.text())
    }
}

/// Decode a chat completion body. Some routers stream server-sent events even when `stream` is
/// false, so a `data:` body is folded into one response by joining the chunk deltas.
fn parse_chat_body(body: &str) -> Result<ChatCompletionResponse> {
    let trimmed = body.trim_start();
    if !trimmed.starts_with("data:") {
        return serde_json::from_str(trimmed).map_err(|e| Error::msg(format!("Failed to parse chat response: {e}")));
    }

    let mut content = String::new();
    let mut model = String::new();
    let mut finish_reason = None;
    for line in trimmed.lines() {
        let Some(payload) = line.trim().strip_prefix("data:") else {
            continue;
        };
        let payload = payload.trim();
        if payload.is_empty() || payload == "[DONE]" {
            continue;
        }
        let Ok(chunk) = serde_json::from_str::<serde_json::Value>(payload) else {
            continue;
        };
        if model.is_empty() {
            if let Some(name) = chunk["model"].as_str() {
                model = name.to_string();
            }
        }
        let choice = &chunk["choices"][0];
        if let Some(text) = choice["delta"]["content"]
            .as_str()
            .or_else(|| choice["message"]["content"].as_str())
        {
            content.push_str(text);
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            finish_reason = Some(reason.to_string());
        }
    }

    if content.is_empty() {
        return Err(Error::msg(
            "Failed to parse chat response: streamed reply had no content",
        ));
    }

    Ok(ChatCompletionResponse {
        id: String::new(),
        object: "chat.completion".to_string(),
        created: 0,
        model,
        choices: vec![ChatCompletionChoice {
            index: 0,
            message: ChatMessage::assistant(content),
            finish_reason,
        }],
        usage: ChatCompletionUsage::default(),
    })
}
