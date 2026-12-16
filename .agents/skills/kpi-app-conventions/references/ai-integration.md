# AI Integration Patterns

Patterns for calling AI models (OpenAI-compatible) from a laravel-rust app. This app's proxy (`9router.sebelahwc.my.id`) and similar proxies return Server-Sent Events (SSE) even when `stream` isn't explicitly set. The response body looks like:

```
data: {"id":"chatcmpl-...","object":"chat.completion.chunk","created":...,"model":"claude-3-5-sonnet",...}
data: {"id":"chatcmpl-...","object":"chat.completion.chunk","created":...,"model":"claude-3-5-sonnet",...}
```

## 1. Explicitly disable streaming

Send `stream: false` in the request body. Some proxies ignore it, so also handle the SSE case.

```rust
// src/integration/ai/dto.rs
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatCompletionRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_format: Option<ResponseFormat>,
    /// Explicitly disable streaming to get a single JSON response.
    #[serde(rename = "stream")]
    pub stream: bool,
}
```

```rust
// In the HTTP client:
let request = ChatCompletionRequest {
    model: cfg.model.clone(),
    messages: messages.to_vec(),
    temperature: opts.temperature,
    max_tokens: opts.max_tokens,
    response_format: opts.response_format,
    stream: false,  // always send false
};
```

## 2. Parse SSE streaming responses

Even with `stream: false`, some proxies return SSE. The client must detect and parse both formats:

```rust
// src/integration/ai/http_client.rs
fn parse_chat_body(body: &str) -> Result<ChatCompletionResponse> {
    let trimmed = body.trim_start();
    if !trimmed.starts_with("data:") {
        // Regular JSON response
        return serde_json::from_str(trimmed)
            .map_err(|e| Error::msg(format!("Failed to parse chat response: {e}")));
    }

    // SSE streaming response — fold chunks into one response
    let mut content = String::new();
    let mut model = String::new();
    let mut finish_reason = None;
    for line in trimmed.lines() {
        let Some(payload) = line.trim().strip_prefix("data:") else { continue };
        let payload = payload.trim();
        if payload.is_empty() || payload == "[DONE]" {
            continue;
        }
        let Ok(chunk) = serde_json::from_str::<serde_json::Value>(payload) else { continue };
        if model.is_empty() {
            if let Some(name) = chunk["model"].as_str() {
                model = name.to_string();
            }
        }
        let choice = &chunk["choices"][0];
        if let Some(text) = choice["delta"]["content"].as_str()
            .or_else(|| choice["message"]["content"].as_str()) {
            content.push_str(text);
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            finish_reason = Some(reason.to_string());
        }
    }

    if content.is_empty() {
        return Err(Error::msg("Failed to parse chat response: streamed reply had no content"));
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
```

## 3. Response DTOs with defaults for partial data

SSE chunks may not include all metadata (`id`, `usage`, `created`). Use `#[serde(default)]`:

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatCompletionResponse {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub object: String,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub model: String,
    pub choices: Vec<ChatCompletionChoice>,
    #[serde(default)]
    pub usage: ChatCompletionUsage,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChatCompletionUsage {
    #[serde(default)]
    pub prompt_tokens: u32,
    #[serde(default)]
    pub completion_tokens: u32,
    #[serde(default)]
    pub total_tokens: u32,
}
```

## 4. Connectivity test pattern

Try `/models` endpoint first, fall back to 1-token chat:

```rust
// Try /models endpoint first
match client.list_models(&cfg_dto).await {
    Ok(models) if !models.is_empty() => return Ok(("models".to_string(), models)),
    Ok(_) => {}  // Empty models list, fall through to chat test
    Err(_) => {} // Models endpoint failed, fall through to chat test
}

// Fallback: 1-token chat completion test
let test_messages = vec![ChatMessage::user("ping")];
let opts = ChatOpts {
    max_tokens: Some(1),
    temperature: Some(0.0),
    response_format: None,
};
client.chat(&cfg_dto, &test_messages, opts).await?;
Ok(("chat".to_string(), vec![]))
```

## 5. Sync generate vs async generate

This project uses **sync generate** for AI (explicit user exception to "no external call during a request"). The handler calls the AI client directly and returns proposals JSON. TaskMgr task creation still goes through outbox + queue.

- Generate: `POST /api/ai-tasks` → sync AI call → return `{ok: true, proposals: ProposedTask[]}`
- Approve: `POST /api/ai-generations/approve` → create `ai_generations` + outbox → dispatch job → background sync to TaskMgr

This pattern is a **user-approved exception** to the repo invariant "no external call during a request". Carry the answer verbatim in the brief context labelled as a user-approved exception so workers do not "fix" it back.

## 6. Config storage

Per-user DB config with encrypted `api_key`:

```rust
// src/models/ai_config.rs
#[model]
pub struct AiConfig {
    pub id: i64,
    pub user_id: u64,
    pub base_url: String,
    #[serde(skip)]
    pub api_key_encrypted: String,
    pub model: String,
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl AiConfig {
    pub fn api_key(&self) -> Result<String, laravel::Error> {
        crypt::decrypt_string(&self.api_key_encrypted)
    }
    pub fn set_api_key(&mut self, plaintext: &str) -> Result<(), laravel::Error> {
        self.api_key_encrypted = crypt::encrypt_string(plaintext)?;
        Ok(())
    }
    pub fn masked_api_key(&self) -> Result<String, laravel::Error> {
        let key = self.api_key()?;
        if key.len() <= 8 { return Ok("••••••••".to_string()); }
        let prefix = &key[..4];
        let suffix = &key[key.len() - 4..];
        Ok(format!(
            "{}{}••••{}",
            prefix,
            "•".repeat(key.len().saturating_sub(8)),
            suffix
        ))
    }
}
```