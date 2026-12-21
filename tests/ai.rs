//! Tests for AI configuration, gateway, parser, and handlers.

use app::actions::ai::save_ai_config;
use app::actions::roles::sync_roles_and_permissions;
use app::integration::ai::{
    AiClient, AiConfigDto, AiHttpClient, ChatMessage, ChatOpts, ProductModuleRef, parse_ai_tasks,
};
use app::models::{AiConfig, Module, Product, User};
use laravel::crypt;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;
use spatie_permission::HasRoles;

const TEST_BASE_URL: &str = "https://api.example.com/v1";
const TEST_MODEL: &str = "gpt-4o";
const TEST_API_KEY: &str = "sk-testkey1234567890";

fn ai_config_dto() -> AiConfigDto {
    AiConfigDto {
        base_url: TEST_BASE_URL.to_string(),
        api_key: TEST_API_KEY.to_string(),
        model: TEST_MODEL.to_string(),
    }
}

async fn create_lead_user() -> User {
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory()
        .taskmgr("lead.user")
        .create()
        .await
        .expect("user created");
    user.assign_role("lead").await.expect("role assigned");
    user
}

async fn create_member_user() -> User {
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory()
        .taskmgr("member.user")
        .create()
        .await
        .expect("user created");
    user.assign_role("anggota").await.expect("role assigned");
    user
}

async fn seed_mirror_products_and_modules() {
    // Products
    create!(Product {
        product_code: "PRD-AUTH".to_string(),
        name: "Authentication Service".to_string(),
        category: Some("Core".to_string()),
        is_synced: true,
        last_synced_at: None,
    })
    .await
    .expect("product 1");
    create!(Product {
        product_code: "PRD-BILLING".to_string(),
        name: "Billing System".to_string(),
        category: Some("Core".to_string()),
        is_synced: true,
        last_synced_at: None,
    })
    .await
    .expect("product 2");

    // Modules (active)
    create!(Module {
        code: "MOD-LOGIN".to_string(),
        name: "Login Module".to_string(),
        product_code: "PRD-AUTH".to_string(),
        parent_code: None,
        level: Some(1),
        is_active: true,
    })
    .await
    .expect("module 1");
    create!(Module {
        code: "MOD-REGISTER".to_string(),
        name: "Registration Module".to_string(),
        product_code: "PRD-AUTH".to_string(),
        parent_code: Some("MOD-LOGIN".to_string()),
        level: Some(2),
        is_active: true,
    })
    .await
    .expect("module 2");
    create!(Module {
        code: "MOD-INVOICE".to_string(),
        name: "Invoice Module".to_string(),
        product_code: "PRD-BILLING".to_string(),
        parent_code: None,
        level: Some(1),
        is_active: true,
    })
    .await
    .expect("module 3");
}

#[laravel::test]
async fn ai_config_encrypts_and_decrypts_the_api_key(_app: Application) -> laravel::Result<()> {
    let encrypted = crypt::encrypt_string(TEST_API_KEY)?;
    assert_ne!(encrypted, TEST_API_KEY);
    assert!(!encrypted.contains("testkey"));

    let mut config = create!(AiConfig {
        user_id: 42,
        base_url: TEST_BASE_URL.to_string(),
        api_key_encrypted: encrypted.clone(),
        model: TEST_MODEL.to_string(),
        is_active: true,
    })
    .await?;

    // Decrypt via model method
    let decrypted = config.api_key()?;
    assert_eq!(decrypted, TEST_API_KEY);

    // Masked key never leaks plaintext
    let masked = config.masked_api_key()?;
    assert!(masked.starts_with("sk-t"));
    assert!(masked.ends_with("7890"));
    assert!(!masked.contains("testkey"));
    assert!(!masked.contains("1234"));
    assert!(!masked.contains("5678"));

    // Short key returns all bullets
    config.set_api_key("short")?;
    update!(config {
        api_key_encrypted: config.api_key_encrypted.clone()
    })
    .await?;
    let masked_short = config.masked_api_key()?;
    assert_eq!(masked_short, "••••••••");

    Ok(())
}

#[laravel::test]
async fn ai_http_client_lists_models_successfully(_app: Application) -> laravel::Result<()> {
    let http = client::fake().with(
        "api.example.com/v1/models",
        json!({
            "object": "list",
            "data": [
                { "id": "gpt-4o", "object": "model", "created": 1, "owned_by": "openai" },
                { "id": "gpt-4o-mini", "object": "model", "created": 2, "owned_by": "openai" }
            ]
        }),
    );

    let models = AiHttpClient.list_models(&ai_config_dto()).await?;

    assert_eq!(models.len(), 2);
    assert_eq!(models[0], "gpt-4o");
    assert_eq!(models[1], "gpt-4o-mini");

    http.assert_sent(|request| request.has_header("authorization", &format!("Bearer {}", TEST_API_KEY)));

    Ok(())
}

#[laravel::test]
async fn ai_http_client_chat_returns_completion(_app: Application) -> laravel::Result<()> {
    let http = client::fake().with(
        "api.example.com/v1/chat/completions",
        json!({
            "id": "chatcmpl-123",
            "object": "chat.completion",
            "created": 1_700_000_000,
            "model": "gpt-4o",
            "choices": [{
                "index": 0,
                "message": { "role": "assistant", "content": "Hello!" },
                "finish_reason": "stop"
            }],
            "usage": { "prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15 }
        }),
    );

    let messages = vec![ChatMessage::user("Hi")];
    let opts = ChatOpts::default();
    let response = AiHttpClient.chat(&ai_config_dto(), &messages, opts).await?;

    assert_eq!(response.model, "gpt-4o");
    assert_eq!(response.choices.len(), 1);
    assert_eq!(response.choices[0].message.content_text(), "Hello!");
    assert_eq!(response.usage.total_tokens, 15);

    http.assert_sent(|request| {
        request.method() == "POST" && request.has_header("authorization", &format!("Bearer {}", TEST_API_KEY))
    });

    Ok(())
}

#[laravel::test]
async fn ai_http_client_chat_non_2xx_returns_error(_app: Application) -> laravel::Result<()> {
    let http = client::fake().with(
        "api.example.com/v1/chat/completions",
        client::response().status(400).json(json!({
            "error": { "message": "Invalid API key", "type": "authentication_error" }
        })),
    );

    let messages = vec![ChatMessage::user("Hi")];
    let opts = ChatOpts::default();
    let err = AiHttpClient.chat(&ai_config_dto(), &messages, opts).await.unwrap_err();

    assert!(err.to_string().contains("400"));
    assert!(err.to_string().contains("Invalid API key"));

    http.assert_sent_count(1);

    Ok(())
}

#[laravel::test]
fn parser_parses_valid_task_array() {
    let allowed_products = vec!["PRD-AUTH".to_string()];
    let allowed_modules = vec![ProductModuleRef {
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
    }];

    let response = r#"[
        {
            "title": "Add login endpoint",
            "description": "Implement POST /api/auth/login",
            "product_code": "PRD-AUTH",
            "module_code": "MOD-LOGIN",
            "type_code": "FEATURE",
            "severity_code": "HIGH",
            "priority_code": "HIGH",
            "estimated_hours": 4.0
        }
    ]"#;

    let tasks = parse_ai_tasks(response, &allowed_products, &allowed_modules, &[]).expect("parse ok");

    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "Add login endpoint");
    assert_eq!(tasks[0].product_code, "PRD-AUTH");
    assert_eq!(tasks[0].module_code, "MOD-LOGIN");
    assert_eq!(tasks[0].type_code, "FEATURE");
    assert_eq!(tasks[0].severity_code, "HIGH");
    assert_eq!(tasks[0].priority_code, "HIGH");
    assert_eq!(tasks[0].estimated_hours, Some(4.0));
}

#[laravel::test]
fn parser_drops_unknown_product_code() {
    let allowed_products = vec!["PRD-AUTH".to_string()];
    let allowed_modules = vec![ProductModuleRef {
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
    }];

    let response = r#"[
        { "title": "Valid", "description": "d", "product_code": "PRD-AUTH", "module_code": "MOD-LOGIN", "type_code": "FEATURE", "severity_code": "MEDIUM", "priority_code": "NORMAL" },
        { "title": "Unknown product", "description": "d", "product_code": "PRD-UNKNOWN", "module_code": "MOD-LOGIN", "type_code": "FEATURE", "severity_code": "MEDIUM", "priority_code": "NORMAL" }
    ]"#;

    let tasks = parse_ai_tasks(response, &allowed_products, &allowed_modules, &[]).expect("parse ok");

    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "Valid");
}

#[laravel::test]
fn parser_drops_unknown_module_code() {
    let allowed_products = vec!["PRD-AUTH".to_string()];
    let allowed_modules = vec![ProductModuleRef {
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
    }];

    let response = r#"[
        { "title": "Valid", "description": "d", "product_code": "PRD-AUTH", "module_code": "MOD-LOGIN", "type_code": "FEATURE", "severity_code": "MEDIUM", "priority_code": "NORMAL" },
        { "title": "Unknown module", "description": "d", "product_code": "PRD-AUTH", "module_code": "MOD-UNKNOWN", "type_code": "FEATURE", "severity_code": "MEDIUM", "priority_code": "NORMAL" }
    ]"#;

    let tasks = parse_ai_tasks(response, &allowed_products, &allowed_modules, &[]).expect("parse ok");

    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "Valid");
}

#[laravel::test]
fn parser_drops_invalid_type_severity_priority_codes() {
    let allowed_products = vec!["PRD-AUTH".to_string()];
    let allowed_modules = vec![ProductModuleRef {
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
    }];

    let response = r#"[
        { "title": "Valid", "description": "d", "product_code": "PRD-AUTH", "module_code": "MOD-LOGIN", "type_code": "FEATURE", "severity_code": "HIGH", "priority_code": "HIGH" },
        { "title": "Bad type", "description": "d", "product_code": "PRD-AUTH", "module_code": "MOD-LOGIN", "type_code": "INVALID", "severity_code": "HIGH", "priority_code": "HIGH" },
        { "title": "Bad severity", "description": "d", "product_code": "PRD-AUTH", "module_code": "MOD-LOGIN", "type_code": "FEATURE", "severity_code": "INVALID", "priority_code": "HIGH" },
        { "title": "Bad priority", "description": "d", "product_code": "PRD-AUTH", "module_code": "MOD-LOGIN", "type_code": "FEATURE", "severity_code": "HIGH", "priority_code": "INVALID" }
    ]"#;

    let tasks = parse_ai_tasks(response, &allowed_products, &allowed_modules, &[]).expect("parse ok");

    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "Valid");
}

#[laravel::test]
fn parser_tolerates_code_fenced_json() {
    let allowed_products = vec!["PRD-AUTH".to_string()];
    let allowed_modules = vec![ProductModuleRef {
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
    }];

    let response = r#"```json
[
    {
        "title": "Fenced task",
        "description": "desc",
        "product_code": "PRD-AUTH",
        "module_code": "MOD-LOGIN",
        "type_code": "FEATURE",
        "severity_code": "MEDIUM",
        "priority_code": "NORMAL"
    }
]
```"#;

    let tasks = parse_ai_tasks(response, &allowed_products, &allowed_modules, &[]).expect("parse ok");

    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "Fenced task");
}

#[laravel::test]
fn parser_tolerates_fenced_without_language() {
    let allowed_products = vec!["PRD-AUTH".to_string()];
    let allowed_modules = vec![ProductModuleRef {
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
    }];

    let response = r#"```
[
    {
        "title": "No lang fence",
        "description": "desc",
        "product_code": "PRD-AUTH",
        "module_code": "MOD-LOGIN",
        "type_code": "FEATURE",
        "severity_code": "MEDIUM",
        "priority_code": "NORMAL"
    }
]
```"#;

    let tasks = parse_ai_tasks(response, &allowed_products, &allowed_modules, &[]).expect("parse ok");

    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "No lang fence");
}

#[laravel::test]
fn parser_extracts_array_wrapped_in_object() {
    let allowed_products = vec!["PRD-AUTH".to_string()];
    let allowed_modules = vec![ProductModuleRef {
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
    }];

    // Some providers with response_format=json_object wrap the array in an object
    let response = r#"{
        "tasks": [
            {
                "title": "Wrapped task",
                "description": "desc",
                "product_code": "PRD-AUTH",
                "module_code": "MOD-LOGIN",
                "type_code": "FEATURE",
                "severity_code": "MEDIUM",
                "priority_code": "NORMAL"
            }
        ]
    }"#;

    let tasks = parse_ai_tasks(response, &allowed_products, &allowed_modules, &[]).expect("parse ok");

    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "Wrapped task");
}

#[laravel::test]
fn parser_recovers_truncated_array() {
    let allowed_products = vec!["PRD-AUTH".to_string()];
    let allowed_modules = vec![ProductModuleRef {
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
    }];

    // Truncated response - missing closing ]
    let response = r#"[
        {
            "title": "Complete task one",
            "description": "desc",
            "product_code": "PRD-AUTH",
            "module_code": "MOD-LOGIN",
            "type_code": "FEATURE",
            "severity_code": "MEDIUM",
            "priority_code": "NORMAL"
        },
        {
            "title": "Complete task two",
            "description": "desc",
            "product_code": "PRD-AUTH",
            "module_code": "MOD-LOGIN",
            "type_code": "BUG",
            "severity_code": "HIGH",
            "priority_code": "HIGH"
        },
        {
            "title": "Incomplete tas"#;

    let tasks = parse_ai_tasks(response, &allowed_products, &allowed_modules, &[]).expect("parse ok");

    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[0].title, "Complete task one");
    assert_eq!(tasks[1].title, "Complete task two");
}

#[laravel::test]
fn parser_rejects_non_array_response() {
    let allowed_products = vec!["PRD-AUTH".to_string()];
    let allowed_modules = vec![ProductModuleRef {
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
    }];

    // Single object, not array
    let response = r#"{"title": "Not an array", "description": "d"}"#;
    let result = parse_ai_tasks(response, &allowed_products, &allowed_modules, &[]);
    assert!(result.is_err());

    // Plain text
    let result = parse_ai_tasks("just some text", &allowed_products, &allowed_modules, &[]);
    assert!(result.is_err());
}

#[laravel::test]
async fn guest_cannot_access_ai_settings_page(app: Application) {
    app.get("/ai/settings").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn guest_cannot_post_ai_settings(app: Application) {
    app.post("/ai/settings")
        .form([
            ("base_url", TEST_BASE_URL),
            ("api_key", TEST_API_KEY),
            ("model", TEST_MODEL),
        ])
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn guest_cannot_test_ai_connection(app: Application) {
    app.post("/ai/test").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn guest_cannot_generate_ai_tasks_api(app: Application) {
    app.post("/api/ai-tasks")
        .json(json!({ "text": "Add login feature with proper validation and error handling", "product_codes": [] }))
        .await
        .assert_unauthorized();
}

#[laravel::test]
async fn non_lead_cannot_access_ai_settings_page(app: Application) {
    let user = create_member_user().await;

    app.get("/ai/settings").acting_as(&user).await.assert_not_found();
}

#[laravel::test]
async fn non_lead_cannot_post_ai_settings(app: Application) {
    let user = create_member_user().await;

    app.post("/ai/settings")
        .acting_as(&user)
        .form([
            ("base_url", TEST_BASE_URL),
            ("api_key", TEST_API_KEY),
            ("model", TEST_MODEL),
        ])
        .await
        .assert_not_found();
}

#[laravel::test]
async fn non_lead_cannot_test_ai_connection(app: Application) {
    let user = create_member_user().await;

    app.post("/ai/test").acting_as(&user).await.assert_not_found();
}

#[laravel::test]
async fn non_lead_cannot_generate_ai_tasks_api(app: Application) {
    let user = create_member_user().await;

    app.post("/api/ai-tasks")
        .acting_as(&user)
        .json(json!({ "text": "Add login feature with proper validation and error handling", "product_codes": [] }))
        .await
        .assert_not_found();
}

#[laravel::test]
async fn lead_can_save_ai_config_and_key_is_encrypted(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;

    let http = client::fake();

    app.post("/ai/settings")
        .acting_as(&user)
        .form([
            ("base_url", TEST_BASE_URL),
            ("api_key", TEST_API_KEY),
            ("model", TEST_MODEL),
        ])
        .await
        .assert_redirect();

    // Verify DB: config exists with encrypted key
    let config = AiConfig::query()
        .filter(AiConfig::user_id.eq(user.id))
        .first()
        .await?
        .expect("config saved");

    assert_eq!(config.base_url, TEST_BASE_URL);
    assert_eq!(config.model, TEST_MODEL);
    assert!(config.is_active);
    assert_ne!(config.api_key_encrypted, TEST_API_KEY);
    assert!(!config.api_key_encrypted.contains("testkey"));

    // Decrypt matches original
    let decrypted = config.api_key()?;
    assert_eq!(decrypted, TEST_API_KEY);

    http.assert_nothing_sent(); // No external call on save
    Ok(())
}

#[laravel::test]
async fn lead_can_test_ai_connection_via_models_endpoint(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;

    // Save config first
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let http = client::fake().with(
        "api.example.com/v1/models",
        json!({
            "object": "list",
            "data": [
                { "id": "gpt-4o", "object": "model", "created": 1, "owned_by": "openai" },
                { "id": "gpt-4o-mini", "object": "model", "created": 2, "owned_by": "openai" }
            ]
        }),
    );

    app.post("/ai/test")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json(json!({
            "ok": true,
            "via": "models",
            "models": ["gpt-4o", "gpt-4o-mini"],
            "count": 2
        }));

    http.assert_sent(|request| request.has_header("authorization", &format!("Bearer {}", TEST_API_KEY)));
    Ok(())
}

#[laravel::test]
async fn lead_can_generate_ai_tasks_limited_to_mirrored_products(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;

    // Seed mirror
    seed_mirror_products_and_modules().await;

    // Save active config
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    // Fake AI chat response: one valid task, one with unknown product, one with unknown module
    let http = client::fake().with(
        "api.example.com/v1/chat/completions",
        json!({
            "id": "chatcmpl-test",
            "object": "chat.completion",
            "created": 1_700_000_000,
            "model": "gpt-4o",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": r#"[
                        {
                            "title": "Valid task",
                            "description": "Implement login",
                            "product_code": "PRD-AUTH",
                            "module_code": "MOD-LOGIN",
                            "type_code": "FEATURE",
                            "severity_code": "HIGH",
                            "priority_code": "HIGH",
                            "estimated_hours": 4.0
                        },
                        {
                            "title": "Unknown product",
                            "description": "Should be dropped",
                            "product_code": "PRD-UNKNOWN",
                            "module_code": "MOD-LOGIN",
                            "type_code": "FEATURE",
                            "severity_code": "HIGH",
                            "priority_code": "HIGH"
                        },
                        {
                            "title": "Unknown module",
                            "description": "Should be dropped",
                            "product_code": "PRD-AUTH",
                            "module_code": "MOD-UNKNOWN",
                            "type_code": "FEATURE",
                            "severity_code": "HIGH",
                            "priority_code": "HIGH"
                        }
                    ]"#
                },
                "finish_reason": "stop"
            }],
            "usage": { "prompt_tokens": 100, "completion_tokens": 50, "total_tokens": 150 }
        }),
    );

    let resp = app
        .post("/api/ai-tasks")
        .acting_as(&user)
        .json(json!({ "text": "Add user authentication with login and registration modules", "product_codes": [] }))
        .await;

    resp.assert_ok()
        .assert_json_path("ok", json!(true))
        .assert_json_path("proposals.0.title", json!("Valid task"))
        .assert_json_path("proposals.0.product_code", json!("PRD-AUTH"))
        .assert_json_path("proposals.0.module_code", json!("MOD-LOGIN"));

    let body: serde_json::Value = resp.json();
    let proposals = body["proposals"].as_array().unwrap();

    // Only the valid task should be returned
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0]["title"], "Valid task");
    assert_eq!(proposals[0]["product_code"], "PRD-AUTH");
    assert_eq!(proposals[0]["module_code"], "MOD-LOGIN");

    http.assert_sent(|request| {
        request.method() == "POST" && request.has_header("authorization", &format!("Bearer {}", TEST_API_KEY))
    });
    Ok(())
}

#[laravel::test]
async fn generate_ai_tasks_rejects_short_text(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let http = client::fake();

    app.post("/api/ai-tasks")
        .acting_as(&user)
        .json(json!({ "text": "short", "product_codes": [] }))
        .await
        .assert_unprocessable();

    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test]
async fn generate_ai_tasks_rejects_when_no_mirrored_products(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    // No products/modules seeded
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let http = client::fake();

    let resp = app
        .post("/api/ai-tasks")
        .acting_as(&user)
        .json(json!({ "text": "Add a new feature with proper validation and error handling", "product_codes": [] }))
        .await;

    // Sync handler returns 422 directly when no mirrored products
    resp.assert_unprocessable().assert_json_path(
        "errors.text.0",
        json!("Belum ada produk aktif pada mirror TaskMgr. Sinkronkan master produk terlebih dahulu."),
    );

    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test]
async fn generate_ai_tasks_filters_by_product_codes(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let http = client::fake().with(
        "api.example.com/v1/chat/completions",
        json!({
            "id": "chatcmpl-test",
            "object": "chat.completion",
            "created": 1_700_000_000,
            "model": "gpt-4o",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": r#"[
                        {
                            "title": "Billing task",
                            "description": "Add invoice",
                            "product_code": "PRD-BILLING",
                            "module_code": "MOD-INVOICE",
                            "type_code": "FEATURE",
                            "severity_code": "MEDIUM",
                            "priority_code": "NORMAL"
                        }
                    ]"#
                },
                "finish_reason": "stop"
            }],
            "usage": { "prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15 }
        }),
    );

    // Request with product_codes filter to only PRD-BILLING
    let resp = app
        .post("/api/ai-tasks")
        .acting_as(&user)
        .json(json!({ "text": "Add billing invoice feature", "product_codes": ["PRD-BILLING"] }))
        .await;

    resp.assert_ok()
        .assert_json_path("ok", json!(true))
        .assert_json_path("proposals.0.title", json!("Billing task"))
        .assert_json_path("proposals.0.product_code", json!("PRD-BILLING"))
        .assert_json_path("proposals.0.module_code", json!("MOD-INVOICE"));

    let body: serde_json::Value = resp.json();
    let proposals = body["proposals"].as_array().unwrap();

    // Only the billing task should be returned
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0]["title"], "Billing task");

    http.assert_sent_count(1);
    Ok(())
}

#[laravel::test]
async fn saving_over_an_existing_default_config_persists(_app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    let default = app::actions::ai::get_or_create_ai_config(user.id).await?;
    assert!(!default.is_active);

    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let config = AiConfig::query()
        .filter(AiConfig::user_id.eq(user.id))
        .first()
        .await?
        .expect("config");
    assert_eq!(config.base_url, TEST_BASE_URL);
    assert_eq!(config.model, TEST_MODEL);
    assert!(config.is_active);
    assert_eq!(config.api_key()?, TEST_API_KEY);
    Ok(())
}

#[laravel::test]
fn parser_accepts_known_assignee() {
    let allowed_products = vec!["PRD-AUTH".to_string()];
    let allowed_modules = vec![ProductModuleRef {
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
    }];
    let allowed_assignees = vec!["tm-42".to_string()];

    let response = r#"[
        {
            "title": "Task with assignee",
            "description": "desc",
            "product_code": "PRD-AUTH",
            "module_code": "MOD-LOGIN",
            "type_code": "FEATURE",
            "severity_code": "MEDIUM",
            "priority_code": "NORMAL",
            "assignee_user_id": "tm-42"
        }
    ]"#;

    let tasks = parse_ai_tasks(response, &allowed_products, &allowed_modules, &allowed_assignees).expect("parse ok");

    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].assignee_user_id, Some("tm-42".to_string()));
}

#[laravel::test]
fn parser_drops_unknown_assignee_and_accepts_camel_case() {
    let allowed_products = vec!["PRD-AUTH".to_string()];
    let allowed_modules = vec![ProductModuleRef {
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
    }];
    let allowed_assignees = vec!["tm-42".to_string()];

    // Unknown assignee_user_id -> None
    let response1 = r#"[
        {
            "title": "Unknown assignee",
            "description": "desc",
            "product_code": "PRD-AUTH",
            "module_code": "MOD-LOGIN",
            "type_code": "FEATURE",
            "severity_code": "MEDIUM",
            "priority_code": "NORMAL",
            "assignee_user_id": "tm-999"
        }
    ]"#;
    let tasks1 = parse_ai_tasks(response1, &allowed_products, &allowed_modules, &allowed_assignees).expect("parse ok");
    assert_eq!(tasks1.len(), 1);
    assert_eq!(tasks1[0].assignee_user_id, None);

    // CamelCase assigneeUserID fallback -> None for unknown
    let response2 = r#"[
        {
            "title": "CamelCase unknown",
            "description": "desc",
            "product_code": "PRD-AUTH",
            "module_code": "MOD-LOGIN",
            "type_code": "FEATURE",
            "severity_code": "MEDIUM",
            "priority_code": "NORMAL",
            "assigneeUserID": "tm-999"
        }
    ]"#;
    let tasks2 = parse_ai_tasks(response2, &allowed_products, &allowed_modules, &allowed_assignees).expect("parse ok");
    assert_eq!(tasks2.len(), 1);
    assert_eq!(tasks2[0].assignee_user_id, None);

    // CamelCase known -> accepted
    let response3 = r#"[
        {
            "title": "CamelCase known",
            "description": "desc",
            "product_code": "PRD-AUTH",
            "module_code": "MOD-LOGIN",
            "type_code": "FEATURE",
            "severity_code": "MEDIUM",
            "priority_code": "NORMAL",
            "assigneeUserID": "tm-42"
        }
    ]"#;
    let tasks3 = parse_ai_tasks(response3, &allowed_products, &allowed_modules, &allowed_assignees).expect("parse ok");
    assert_eq!(tasks3.len(), 1);
    assert_eq!(tasks3[0].assignee_user_id, Some("tm-42".to_string()));
}
