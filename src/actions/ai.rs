//! Domain actions for AI configuration and task generation.

use crate::integration::ai::{
    AiClient, AiConfigDto, AiHttpClient, ChatMessage, ChatOpts, JsonSchemaDef, ProductModuleRef, ProposedTask,
    ResponseFormat, SYSTEM_PROMPT_TASK_BUILDER,
};
use crate::models::{AiConfig, Module, Product, User};
use laravel::crypt;
use laravel::model::create;
use laravel::validation::invalid;
use laravel::{Error, Result};

/// Get or create AI configuration for a user.
pub async fn get_or_create_ai_config(user_id: u64) -> Result<AiConfig> {
    let config = AiConfig::query()
        .filter(crate::models::AiConfig::user_id.eq(user_id))
        .first()
        .await?;

    match config {
        Some(cfg) => Ok(cfg),
        None => {
            // Create default inactive config with encrypted empty key
            let encrypted_empty = crypt::encrypt_string("")?;
            create!(AiConfig {
                user_id,
                base_url: "https://api.openai.com/v1".to_string(),
                api_key_encrypted: encrypted_empty,
                model: "gpt-4o".to_string(),
                is_active: false,
            })
            .await
        }
    }
}

/// Save AI configuration for a user (upsert).
pub async fn save_ai_config(user_id: u64, base_url: String, api_key: String, model: String) -> Result<AiConfig> {
    let encrypted_key = crypt::encrypt_string(&api_key)?;

    let existing = AiConfig::query()
        .filter(crate::models::AiConfig::user_id.eq(user_id))
        .first()
        .await?;

    if let Some(mut cfg) = existing {
        // Direct query update to ensure persistence
        let now = laravel::now();
        let user_id = user_id as i64;
        laravel::db::query!(
            "UPDATE ai_configs SET base_url = {base_url}, api_key_encrypted = {encrypted_key}, model = {model}, is_active = true, updated_at = {now} WHERE user_id = {user_id}"
        )
        .update()
        .await?;

        // Refresh the model
        cfg.base_url = base_url;
        cfg.api_key_encrypted = encrypted_key;
        cfg.model = model;
        cfg.is_active = true;
        Ok(cfg)
    } else {
        let cfg = create!(AiConfig {
            user_id,
            base_url,
            api_key_encrypted: encrypted_key,
            model,
            is_active: true,
        })
        .await?;
        Ok(cfg)
    }
}

/// Test AI connection using the user's stored config.
/// Tries /models endpoint first, falls back to 1-token chat completion.
/// Returns (via, models_list).
pub async fn test_connection(user_id: u64) -> Result<(String, Vec<String>)> {
    let config = get_or_create_ai_config(user_id).await?;

    if !config.is_active {
        return Err(Error::msg("AI configuration is not active"));
    }

    let cfg_dto: AiConfigDto = (&config).into();
    let client = AiHttpClient;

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

    // If chat works but models list is empty, return empty list with "chat" via
    Ok(("chat".to_string(), vec![]))
}

/// Generate proposed tasks from natural language text.
/// Loads products/modules from the local mirror; `product_codes` is an optional
/// candidate filter (empty = all active mirrored products).
pub async fn generate_tasks(user_id: u64, text: String, product_codes: Vec<String>) -> Result<Vec<ProposedTask>> {
    let config = get_or_create_ai_config(user_id).await?;

    if !config.is_active {
        return Err(Error::msg("AI configuration is not active"));
    }

    if text.trim().is_empty() {
        return Err(Error::msg("Input text cannot be empty"));
    }

    // Load products from the mirror, optionally filtered by candidate codes
    let mut products_query = Product::query();
    if !product_codes.is_empty() {
        products_query = products_query.filter(Product::product_code.is_in(&product_codes));
    }
    let products = products_query.order_by(Product::product_code).get().await?;

    if products.is_empty() {
        invalid!(
            text => "Belum ada produk aktif pada mirror TaskMgr. Sinkronkan master produk terlebih dahulu."
        );
    }

    // Load active modules from the mirror, optionally filtered by product codes
    let mut modules_query = Module::query().filter(Module::is_active.eq(true));
    if !product_codes.is_empty() {
        modules_query = modules_query.filter(Module::product_code.is_in(&product_codes));
    }
    let modules = modules_query.order_by(Module::code).get().await?;

    if modules.is_empty() {
        invalid!(
            text => "Belum ada modul aktif pada mirror TaskMgr. Sinkronkan master modul terlebih dahulu."
        );
    }

    // Build allowed lists for the parser
    let allowed_products: Vec<String> = products.iter().map(|p| p.product_code.clone()).collect();
    let allowed_modules: Vec<ProductModuleRef> = modules
        .iter()
        .map(|m| ProductModuleRef {
            product_code: m.product_code.clone(),
            module_code: m.code.clone(),
        })
        .collect();

    // Mirrored TaskMgr users are the only valid assignees for a proposed task.
    let assignees = User::query()
        .filter(User::left_at.is_null())
        .filter(User::taskmgr_user_id.is_not_null())
        .order_by(User::name)
        .order_by(User::id)
        .get()
        .await?;
    let allowed_assignees: Vec<String> = assignees.iter().filter_map(|u| u.taskmgr_user_id.clone()).collect();

    // Build prompt with product/module names from the mirror
    let products_json = serde_json::to_string(
        &products
            .iter()
            .map(|p| serde_json::json!({ "code": &p.product_code, "name": &p.name }))
            .collect::<Vec<_>>(),
    )?;
    let modules_json = serde_json::to_string(
        &modules
            .iter()
            .map(|m| {
                serde_json::json!({
                    "code": &m.code,
                    "name": &m.name,
                    "product_code": &m.product_code,
                })
            })
            .collect::<Vec<_>>(),
    )?;
    let assignees_json = serde_json::to_string(
        &assignees
            .iter()
            .filter_map(|u| {
                u.taskmgr_user_id
                    .as_ref()
                    .map(|id| serde_json::json!({ "id": id, "name": &u.name }))
            })
            .collect::<Vec<_>>(),
    )?;

    // Build JSON schema for strict structured output (array of tasks)
    let task_schema = build_task_array_schema(&allowed_products, &allowed_modules, &allowed_assignees);

    let user_prompt = format!(
        r#"Available products:
{}

Available modules (with product_code):
{}

Available assignees (optional; use an id only if the request names that person):
{}

User request:
{}

Generate tasks as JSON array."#,
        products_json, modules_json, assignees_json, text
    );

    let messages = vec![
        ChatMessage::system(SYSTEM_PROMPT_TASK_BUILDER),
        ChatMessage::user(user_prompt),
    ];

    let opts = ChatOpts {
        temperature: Some(0.3),
        max_tokens: Some(8000),
        // Use json_schema to enforce array output structure
        response_format: Some(ResponseFormat::JsonSchema {
            format_type: "json_schema".to_string(),
            json_schema: JsonSchemaDef {
                name: "task_array".to_string(),
                schema: task_schema,
                strict: Some(true),
            },
        }),
    };

    let cfg_dto: AiConfigDto = (&config).into();
    let client = AiHttpClient;

    let response = client.chat(&cfg_dto, &messages, opts).await?;

    let content = response
        .choices
        .first()
        .map(|c| c.message.content_text().to_string())
        .unwrap_or_default();

    let tasks = crate::integration::ai::parser::parse_ai_tasks(
        &content,
        &allowed_products,
        &allowed_modules,
        &allowed_assignees,
    )?;

    Ok(tasks)
}

/// Build JSON Schema for an array of task objects with enum constraints from mirror data.
fn build_task_array_schema(
    allowed_products: &[String],
    allowed_modules: &[ProductModuleRef],
    allowed_assignees: &[String],
) -> serde_json::Value {
    // Build product_code enum from allowed products
    let product_enum: Vec<serde_json::Value> = allowed_products.iter().map(|p| serde_json::json!(p)).collect();

    // Build module_code enum from allowed modules (unique codes)
    let mut module_codes: Vec<String> = allowed_modules.iter().map(|m| m.module_code.clone()).collect();
    module_codes.sort();
    module_codes.dedup();
    let module_enum: Vec<serde_json::Value> = module_codes.iter().map(|m| serde_json::json!(m)).collect();

    // Build assignee enum from allowed assignees
    let assignee_enum: Vec<serde_json::Value> = allowed_assignees.iter().map(|a| serde_json::json!(a)).collect();

    // Type, severity, priority enums from constants
    let type_enum = vec!["ANALYSIS", "BUG", "FEATURE", "IMPROVEMENT", "SUBTASK"];
    let severity_enum = vec!["LOW", "MEDIUM", "HIGH", "CRITICAL"];
    let priority_enum = vec!["URGENT", "HIGH", "NORMAL", "LOW"];

    serde_json::json!({
        "type": "array",
        "minItems": 0,
        "maxItems": 15,
        "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["title", "description", "product_code", "module_code", "type_code", "severity_code", "priority_code"],
            "properties": {
                "title": {
                    "type": "string",
                    "maxLength": 120,
                    "description": "Concise, imperative task title"
                },
                "description": {
                    "type": "string",
                    "description": "Markdown: short summary, ## scope bullets, ## acceptance criteria checklist, optional ## edge cases"
                },
                "product_code": {
                    "type": "string",
                    "enum": product_enum,
                    "description": "Must match one of the provided product codes exactly"
                },
                "module_code": {
                    "type": "string",
                    "enum": module_enum,
                    "description": "Must match one of the provided module codes exactly"
                },
                "type_code": {
                    "type": "string",
                    "enum": type_enum,
                    "description": "Task type"
                },
                "severity_code": {
                    "type": "string",
                    "enum": severity_enum,
                    "description": "Task severity"
                },
                "priority_code": {
                    "type": "string",
                    "enum": priority_enum,
                    "description": "Task priority"
                },
                "estimated_hours": {
                    "type": "number",
                    "minimum": 0.5,
                    "maximum": 40.0,
                    "description": "Estimated effort in hours"
                },
                "assignee_user_id": {
                    "type": "string",
                    "enum": assignee_enum,
                    "description": "Must be an id from the provided assignees list; omit when unsure"
                }
            }
        }
    })
}
