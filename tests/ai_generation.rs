//! Tests for AI task generation (Slice 4b - sync generate + approve with outbox).
//! Covers: sync generate → approve (creates generation + outbox) → job processes outbox.

use app::actions::ai::save_ai_config;
use app::actions::ai_generation::{
    ApproveAiTaskJob, approve_generation, deliver_approval_assign, deliver_approval_create,
    update_generation_approval_status,
};
use app::actions::roles::sync_roles_and_permissions;
use app::integration::ai::ProposedTask;
use app::integration::taskmgr::{AssignOutcome, CreateOutcome, GeneralTaskInput, TaskCreator, TaskMgrTask};
use app::models::{
    AiGeneration, IntegrationOutbox, LEAD_SLOT, Module, Product, TaskEstimate, TaskEstimateRevision, User,
};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::queue::fake;
use laravel::testing::prelude::*;
use serde_json::json;
use spatie_permission::HasRoles;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

const TEST_BASE_URL: &str = "https://api.example.com/v1";
const TEST_MODEL: &str = "gpt-4o";
const TEST_API_KEY: &str = "sk-test-key";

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
    create!(Product {
        product_code: "PRD-AUTH".to_string(),
        name: "Auth Service".to_string(),
        category: Some("Core".to_string()),
        is_synced: true,
        last_synced_at: None
    })
    .await
    .ok();
    create!(Product {
        product_code: "PRD-BILLING".to_string(),
        name: "Billing Service".to_string(),
        category: Some("Core".to_string()),
        is_synced: true,
        last_synced_at: None
    })
    .await
    .ok();
    create!(Module {
        product_code: "PRD-AUTH".to_string(),
        code: "MOD-LOGIN".to_string(),
        name: "Login Module".to_string(),
        parent_code: None,
        level: Some(1),
        is_active: true
    })
    .await
    .ok();
    create!(Module {
        product_code: "PRD-AUTH".to_string(),
        code: "MOD-REGISTER".to_string(),
        name: "Register Module".to_string(),
        parent_code: None,
        level: Some(1),
        is_active: true
    })
    .await
    .ok();
    create!(Module {
        product_code: "PRD-BILLING".to_string(),
        code: "MOD-INVOICE".to_string(),
        name: "Invoice Module".to_string(),
        parent_code: None,
        level: Some(1),
        is_active: true
    })
    .await
    .ok();
}

fn created_task(external_id: &str, input: &GeneralTaskInput) -> TaskMgrTask {
    serde_json::from_value(serde_json::json!({
        "taskID": external_id,
        "title": input.title,
        "status": "open",
        "productCode": input.product_code,
        "moduleCode": input.module_code,
        "typeCode": input.type_code,
        "severityCode": input.severity_code,
        "priorityCode": input.priority_code,
        "preAssignedUserID": input.assignee_user_id,
    }))
    .expect("created task payload parses")
}

// Helper fake creators for testing approval job logic
struct FakeCreatorCreated;
impl TaskCreator for FakeCreatorCreated {
    async fn create_task(
        &self,
        _taskmgr: &app::config::services::TaskMgr,
        _task: &app::integration::taskmgr::NewTask,
    ) -> CreateOutcome {
        CreateOutcome::Unreachable("Not implemented".to_string())
    }
    async fn create_general_task(
        &self,
        _taskmgr: &app::config::services::TaskMgr,
        input: &GeneralTaskInput,
    ) -> CreateOutcome {
        CreateOutcome::Created(Box::new(created_task(
            &format!("TASK-{}", Uuid::new_v4().simple()),
            input,
        )))
    }
}

struct FakeCreatorRejected;
impl TaskCreator for FakeCreatorRejected {
    async fn create_task(
        &self,
        _taskmgr: &app::config::services::TaskMgr,
        _task: &app::integration::taskmgr::NewTask,
    ) -> CreateOutcome {
        CreateOutcome::Unreachable("Not implemented".to_string())
    }
    async fn create_general_task(
        &self,
        _taskmgr: &app::config::services::TaskMgr,
        _input: &GeneralTaskInput,
    ) -> CreateOutcome {
        CreateOutcome::Rejected("Validation failed: invalid type code".to_string())
    }
}

struct FakeCreatorUnknown;
impl TaskCreator for FakeCreatorUnknown {
    async fn create_task(
        &self,
        _taskmgr: &app::config::services::TaskMgr,
        _task: &app::integration::taskmgr::NewTask,
    ) -> CreateOutcome {
        CreateOutcome::Unreachable("Not implemented".to_string())
    }
    async fn create_general_task(
        &self,
        _taskmgr: &app::config::services::TaskMgr,
        _input: &GeneralTaskInput,
    ) -> CreateOutcome {
        CreateOutcome::Unknown("TaskMgr timeout".to_string())
    }
}

struct FakeCreatorUnreachable;
impl TaskCreator for FakeCreatorUnreachable {
    async fn create_task(
        &self,
        _taskmgr: &app::config::services::TaskMgr,
        _task: &app::integration::taskmgr::NewTask,
    ) -> CreateOutcome {
        CreateOutcome::Unreachable("Not implemented".to_string())
    }
    async fn create_general_task(
        &self,
        _taskmgr: &app::config::services::TaskMgr,
        _input: &GeneralTaskInput,
    ) -> CreateOutcome {
        CreateOutcome::Unreachable("Connection refused".to_string())
    }
}

#[laravel::test]
async fn guest_cannot_generate_ai_tasks(app: Application) -> laravel::Result<()> {
    let http = client::fake();

    app.post("/api/ai-tasks")
        .json(json!({ "text": "Add login feature with proper validation", "product_codes": [] }))
        .await
        .assert_unauthorized();

    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test]
async fn non_lead_cannot_generate_ai_tasks(app: Application) -> laravel::Result<()> {
    let user = create_member_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    app.post("/api/ai-tasks")
        .acting_as(&user)
        .json(json!({ "text": "Add login feature with proper validation", "product_codes": [] }))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn sync_generate_returns_proposals_directly(app: Application) -> laravel::Result<()> {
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
                            "title": "Implement login endpoint",
                            "description": "Add POST /api/auth/login with validation",
                            "product_code": "PRD-AUTH",
                            "module_code": "MOD-LOGIN",
                            "type_code": "FEATURE",
                            "severity_code": "HIGH",
                            "priority_code": "HIGH",
                            "estimated_hours": 4.0
                        },
                        {
                            "title": "Add registration endpoint",
                            "description": "Add POST /api/auth/register",
                            "product_code": "PRD-AUTH",
                            "module_code": "MOD-REGISTER",
                            "type_code": "FEATURE",
                            "severity_code": "MEDIUM",
                            "priority_code": "NORMAL",
                            "estimated_hours": 3.0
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
        .assert_json_path("proposals.0.title", json!("Implement login endpoint"))
        .assert_json_path("proposals.1.title", json!("Add registration endpoint"));

    // No generation record created
    let count = AiGeneration::query().count().await?;
    assert_eq!(count, 0);

    http.assert_sent_count(1);
    Ok(())
}

#[laravel::test]
async fn sync_generate_filters_by_mirror_products(app: Application) -> laravel::Result<()> {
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
        .assert_json_path("proposals.0.title", json!("Valid task"));

    let body: serde_json::Value = resp.json();
    assert_eq!(body["proposals"].as_array().unwrap().len(), 1);

    http.assert_sent_count(1);
    Ok(())
}

#[laravel::test]
async fn sync_generate_rejects_when_no_mirrored_products(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    // No products/modules seeded
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let resp = app
        .post("/api/ai-tasks")
        .acting_as(&user)
        .json(json!({ "text": "Add a new feature with proper validation and error handling", "product_codes": [] }))
        .await;

    // Should return 422 with validation error
    resp.assert_unprocessable().assert_json_path(
        "errors.text.0",
        json!("Belum ada produk aktif pada mirror TaskMgr. Sinkronkan master produk terlebih dahulu."),
    );

    Ok(())
}

#[laravel::test]
async fn sync_generate_filters_by_product_codes(app: Application) -> laravel::Result<()> {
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
                            "title": "Auth task",
                            "description": "Login feature",
                            "product_code": "PRD-AUTH",
                            "module_code": "MOD-LOGIN",
                            "type_code": "FEATURE",
                            "severity_code": "HIGH",
                            "priority_code": "HIGH"
                        },
                        {
                            "title": "Billing task",
                            "description": "Invoice feature",
                            "product_code": "PRD-BILLING",
                            "module_code": "MOD-INVOICE",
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
        .json(json!({ "text": "Add billing invoice feature", "product_codes": ["PRD-BILLING"] }))
        .await;

    resp.assert_ok()
        .assert_json_path("ok", json!(true))
        .assert_json_path("proposals.0.title", json!("Billing task"));

    let body: serde_json::Value = resp.json();
    assert_eq!(body["proposals"].as_array().unwrap().len(), 1);

    http.assert_sent_count(1);
    Ok(())
}

#[laravel::test]
async fn approve_creates_generation_and_outbox_entries(_app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let queue = fake();

    let proposals = vec![
        ProposedTask {
            title: "Task 1".to_string(),
            description: "Desc 1".to_string(),
            product_code: "PRD-AUTH".to_string(),
            module_code: "MOD-LOGIN".to_string(),
            type_code: "FEATURE".to_string(),
            severity_code: "HIGH".to_string(),
            priority_code: "HIGH".to_string(),
            estimated_hours: Some(4.0),
            lead_estimate_hours: None,
            assignee_user_id: None,
        },
        ProposedTask {
            title: "Task 2".to_string(),
            description: "Desc 2".to_string(),
            product_code: "PRD-AUTH".to_string(),
            module_code: "MOD-REGISTER".to_string(),
            type_code: "FEATURE".to_string(),
            severity_code: "MEDIUM".to_string(),
            priority_code: "NORMAL".to_string(),
            estimated_hours: Some(3.0),
            lead_estimate_hours: None,
            assignee_user_id: None,
        },
    ];

    let (gen_id, approved, queued) =
        approve_generation(user.id, "Test generation".to_string(), vec![], proposals.clone()).await?;

    assert!(gen_id > 0);
    assert_eq!(approved, 2);
    assert_eq!(queued, 2);

    // Verify generation created with correct data
    let generation = AiGeneration::find(gen_id).await?.expect("generation exists");
    assert_eq!(generation.status, "pending_approval");
    assert_eq!(generation.approval_status.as_deref(), Some("pending_approval"));
    assert_eq!(generation.user_id, user.id);
    assert_eq!(generation.text, "Test generation");

    let saved_proposals: Vec<ProposedTask> = serde_json::from_value(generation.proposals.unwrap())?;
    assert_eq!(saved_proposals.len(), 2);
    assert_eq!(saved_proposals[0].title, "Task 1");

    let saved_approved: Vec<ProposedTask> = serde_json::from_value(generation.approved_proposals.unwrap())?;
    assert_eq!(saved_approved.len(), 2);

    // Verify outbox entries created
    let outbox_count = IntegrationOutbox::query()
        .filter(IntegrationOutbox::system.eq("taskmgr"))
        .filter(IntegrationOutbox::event_type.eq("ai.task_created"))
        .filter(IntegrationOutbox::entity_type.eq("ai_generation"))
        .filter(IntegrationOutbox::entity_id.eq(gen_id))
        .count()
        .await?;
    assert_eq!(outbox_count, 2);

    // Verify jobs dispatched
    queue.assert_pushed_times::<ApproveAiTaskJob>(2);

    // The approver is sent to TaskMgr as the reporter.
    let rows = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_id.eq(gen_id))
        .get()
        .await?;
    assert!(rows.iter().all(|row| row.payload["input"]["reporter_name"] == user.name.as_str()));

    Ok(())
}

#[laravel::test]
async fn approve_job_created_upserts_task_and_links(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let queue = fake();

    // Create generation via approve (which now creates it)
    let proposals = vec![ProposedTask {
        title: "Implement login endpoint".to_string(),
        description: "Add POST /api/auth/login with validation".to_string(),
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
        type_code: "FEATURE".to_string(),
        severity_code: "HIGH".to_string(),
        priority_code: "HIGH".to_string(),
        estimated_hours: Some(4.0),
        lead_estimate_hours: None,
        assignee_user_id: None,
    }];
    let (gen_id, approved, queued) = approve_generation(user.id, "Test".to_string(), vec![], proposals).await?;
    assert_eq!(approved, 1);
    assert_eq!(queued, 1);

    let outbox = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_id.eq(gen_id))
        .first()
        .await?
        .expect("outbox entry exists");

    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");
    let creator = FakeCreatorCreated;

    deliver_approval_create::<FakeCreatorCreated>(outbox.id, taskmgr, &creator).await?;
    deliver_approval_assign::<FakeCreatorCreated>(outbox.id, taskmgr, &creator).await?;

    let updated_outbox = IntegrationOutbox::find(outbox.id).await?.expect("outbox exists");
    assert_eq!(updated_outbox.status, "sent");
    assert!(updated_outbox.sent_at.is_some());
    // task_id should be in payload now
    assert!(updated_outbox.payload["task_id"].is_string());

    let updated_gen = AiGeneration::find(gen_id).await?.expect("generation exists");
    assert_eq!(updated_gen.status, "approved");
    assert_eq!(updated_gen.approval_status.as_deref(), Some("approved"));

    queue.assert_pushed_times::<ApproveAiTaskJob>(1);

    Ok(())
}

#[laravel::test]
async fn approve_job_rejected_marks_outbox_failed_no_retry(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let queue = fake();

    let proposals = vec![ProposedTask {
        title: "Bad Task".to_string(),
        description: "Desc".to_string(),
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
        type_code: "FEATURE".to_string(),
        severity_code: "HIGH".to_string(),
        priority_code: "HIGH".to_string(),
        estimated_hours: Some(4.0),
        lead_estimate_hours: None,
        assignee_user_id: None,
    }];
    let (gen_id, _, _) = approve_generation(user.id, "Test".to_string(), vec![], proposals).await?;

    let outbox = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_id.eq(gen_id))
        .first()
        .await?
        .expect("outbox entry exists");

    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");
    let creator = FakeCreatorRejected;

    deliver_approval_create(outbox.id, taskmgr, &creator).await?;
    deliver_approval_assign(outbox.id, taskmgr, &creator).await?;

    let updated_outbox = IntegrationOutbox::find(outbox.id).await?.expect("outbox exists");
    assert_eq!(updated_outbox.status, "failed");
    assert!(updated_outbox.last_error.is_some());
    assert!(updated_outbox.last_error.unwrap().contains("Validation failed"));
    assert!(updated_outbox.next_attempt_at.is_none());

    let updated_gen = AiGeneration::find(gen_id).await?.expect("generation exists");
    assert_eq!(updated_gen.status, "approval_failed");
    assert_eq!(updated_gen.approval_status.as_deref(), Some("approval_failed"));

    queue.assert_pushed_times::<ApproveAiTaskJob>(1);

    Ok(())
}

#[laravel::test]
async fn approve_job_unknown_marks_outbox_failed_no_retry(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let queue = fake();

    let proposals = vec![ProposedTask {
        title: "Bad Task".to_string(),
        description: "Desc".to_string(),
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
        type_code: "FEATURE".to_string(),
        severity_code: "HIGH".to_string(),
        priority_code: "HIGH".to_string(),
        estimated_hours: Some(4.0),
        lead_estimate_hours: None,
        assignee_user_id: None,
    }];
    let (gen_id, _, _) = approve_generation(user.id, "Test".to_string(), vec![], proposals).await?;

    let outbox = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_id.eq(gen_id))
        .first()
        .await?
        .expect("outbox entry exists");

    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");
    let creator = FakeCreatorUnknown;

    deliver_approval_create(outbox.id, taskmgr, &creator).await?;
    deliver_approval_assign(outbox.id, taskmgr, &creator).await?;

    let updated_outbox = IntegrationOutbox::find(outbox.id).await?.expect("outbox exists");
    assert_eq!(updated_outbox.status, "failed");
    assert!(updated_outbox.last_error.is_some());
    assert!(updated_outbox.next_attempt_at.is_none());

    let updated_gen = AiGeneration::find(gen_id).await?.expect("generation exists");
    assert_eq!(updated_gen.status, "approval_failed");
    assert_eq!(updated_gen.approval_status.as_deref(), Some("approval_failed"));

    queue.assert_pushed_times::<ApproveAiTaskJob>(1);

    Ok(())
}

#[laravel::test]
async fn approve_job_unreachable_retries_with_backoff(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let queue = fake();

    let proposals = vec![ProposedTask {
        title: "Bad Task".to_string(),
        description: "Desc".to_string(),
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
        type_code: "FEATURE".to_string(),
        severity_code: "HIGH".to_string(),
        priority_code: "HIGH".to_string(),
        estimated_hours: Some(4.0),
        lead_estimate_hours: None,
        assignee_user_id: None,
    }];
    let (gen_id, _, _) = approve_generation(user.id, "Test".to_string(), vec![], proposals).await?;

    let outbox = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_id.eq(gen_id))
        .first()
        .await?
        .expect("outbox entry exists");

    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");
    let creator = FakeCreatorUnreachable;

    let create_result: laravel::Result<()> = deliver_approval_create(outbox.id, taskmgr, &creator).await;
    if create_result.is_ok() {
        deliver_approval_assign(outbox.id, taskmgr, &creator).await?;
    }
    assert!(create_result.is_err()); // Unreachable returns Err to trigger retry

    let updated_outbox = IntegrationOutbox::find(outbox.id).await?.expect("outbox exists");
    assert_eq!(updated_outbox.status, "queued");
    assert_eq!(updated_outbox.attempts, 1);
    assert!(updated_outbox.last_error.is_some());
    assert!(updated_outbox.next_attempt_at.is_some());

    let updated_gen = AiGeneration::find(gen_id).await?.expect("generation exists");
    assert_eq!(updated_gen.status, "pending_approval");
    assert_eq!(updated_gen.approval_status.as_deref(), Some("pending_approval"));

    queue.assert_pushed_times::<ApproveAiTaskJob>(1);

    Ok(())
}

#[laravel::test]
async fn approve_mixed_outcomes_updates_generation_status(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let queue = fake();

    let proposals = vec![
        ProposedTask {
            title: "Good Task".to_string(),
            description: "Desc 1".to_string(),
            product_code: "PRD-AUTH".to_string(),
            module_code: "MOD-LOGIN".to_string(),
            type_code: "FEATURE".to_string(),
            severity_code: "HIGH".to_string(),
            priority_code: "HIGH".to_string(),
            estimated_hours: Some(4.0),
            lead_estimate_hours: None,
            assignee_user_id: None,
        },
        ProposedTask {
            title: "Bad Task".to_string(),
            description: "Desc 2".to_string(),
            product_code: "PRD-AUTH".to_string(),
            module_code: "MOD-LOGIN".to_string(),
            type_code: "FEATURE".to_string(),
            severity_code: "HIGH".to_string(),
            priority_code: "HIGH".to_string(),
            estimated_hours: Some(4.0),
            lead_estimate_hours: None,
            assignee_user_id: None,
        },
    ];
    let (gen_id, _, _) = approve_generation(user.id, "Test".to_string(), vec![], proposals).await?;

    let outboxes: Vec<IntegrationOutbox> = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_id.eq(gen_id))
        .get()
        .await?;
    assert_eq!(outboxes.len(), 2);

    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");

    deliver_approval_create(outboxes[0].id, taskmgr, &FakeCreatorCreated).await?;
    deliver_approval_assign(outboxes[0].id, taskmgr, &FakeCreatorCreated).await?;
    deliver_approval_create(outboxes[1].id, taskmgr, &FakeCreatorRejected).await?;
    deliver_approval_assign(outboxes[1].id, taskmgr, &FakeCreatorRejected).await?;

    let sent_count = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_id.eq(gen_id))
        .filter(IntegrationOutbox::status.eq("sent"))
        .count()
        .await?;
    let failed_count = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_id.eq(gen_id))
        .filter(IntegrationOutbox::status.eq("failed"))
        .count()
        .await?;
    assert_eq!(sent_count, 1);
    assert_eq!(failed_count, 1);

    let updated_gen = AiGeneration::find(gen_id).await?.expect("generation exists");
    assert_eq!(updated_gen.status, "partial");
    assert_eq!(updated_gen.approval_status.as_deref(), Some("partial"));

    queue.assert_pushed_times::<ApproveAiTaskJob>(2);

    Ok(())
}

#[laravel::test]
async fn update_generation_approval_status_helper(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let queue = fake();

    let proposals = vec![ProposedTask {
        title: "Task".to_string(),
        description: "Desc".to_string(),
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
        type_code: "FEATURE".to_string(),
        severity_code: "HIGH".to_string(),
        priority_code: "HIGH".to_string(),
        estimated_hours: Some(4.0),
        lead_estimate_hours: None,
        assignee_user_id: None,
    }];
    let (gen_id, _, _) = approve_generation(user.id, "Test".to_string(), vec![], proposals).await?;

    let outbox = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_id.eq(gen_id))
        .first()
        .await?
        .expect("outbox entry exists");

    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");

    // Test the helper directly
    update_generation_approval_status(gen_id).await?;

    let r#gen = AiGeneration::find(gen_id).await?.expect("generation exists");
    assert_eq!(r#gen.approval_status.as_deref(), Some("pending_approval"));

    deliver_approval_create(outbox.id, taskmgr, &FakeCreatorCreated).await?;
    deliver_approval_assign(outbox.id, taskmgr, &FakeCreatorCreated).await?;

    let r#gen = AiGeneration::find(gen_id).await?.expect("generation exists");
    assert_eq!(r#gen.approval_status.as_deref(), Some("approved"));

    queue.assert_pushed_times::<ApproveAiTaskJob>(1);

    Ok(())
}

#[laravel::test]
async fn non_lead_cannot_approve_generation(app: Application) -> laravel::Result<()> {
    let lead = create_lead_user().await;
    let member = create_member_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        lead.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    app.post("/api/ai-generations/approve")
        .acting_as(&member)
        .json(json!({
            "text": "Test",
            "product_codes": [],
            "edited_proposals": [{
                "title": "Task",
                "description": "Desc",
                "product_code": "PRD-AUTH",
                "module_code": "MOD-LOGIN",
                "type_code": "FEATURE",
                "severity_code": "HIGH",
                "priority_code": "HIGH"
            }]
        }))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn guest_cannot_approve_generation(app: Application) -> laravel::Result<()> {
    let lead = create_lead_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        lead.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    app.post("/api/ai-generations/approve")
        .json(json!({
            "text": "Test",
            "product_codes": [],
            "edited_proposals": [{
                "title": "Task",
                "description": "Desc",
                "product_code": "PRD-AUTH",
                "module_code": "MOD-LOGIN",
                "type_code": "FEATURE",
                "severity_code": "HIGH",
                "priority_code": "HIGH"
            }]
        }))
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn polling_endpoint_returns_correct_status(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;
    save_ai_config(
        user.id,
        TEST_BASE_URL.to_string(),
        TEST_API_KEY.to_string(),
        TEST_MODEL.to_string(),
    )
    .await?;

    let queue = fake();

    let proposals = vec![ProposedTask {
        title: "Task".to_string(),
        description: "Desc".to_string(),
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
        type_code: "FEATURE".to_string(),
        severity_code: "HIGH".to_string(),
        priority_code: "HIGH".to_string(),
        estimated_hours: Some(4.0),
        lead_estimate_hours: None,
        assignee_user_id: None,
    }];
    let (gen_id, _, _) = approve_generation(user.id, "Test".to_string(), vec![], proposals).await?;

    let resp = app
        .get(format!("/api/ai-generations/{}", gen_id))
        .acting_as(&user)
        .await;
    resp.assert_ok()
        .assert_json_path("status", json!("pending_approval"))
        .assert_json_path("approval_status", json!("pending_approval"))
        .assert_json_path("items.0.status", json!("queued"))
        .assert_json_path("items.0.index", json!(0));

    queue.assert_pushed_times::<ApproveAiTaskJob>(1);

    Ok(())
}

#[laravel::test]
async fn approve_saves_edited_proposals_and_outbox_uses_edited_values(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;

    let queue = fake();

    // Original proposals (from AI)
    let _original = [
        ProposedTask {
            title: "Original 1".to_string(),
            description: "D1".to_string(),
            product_code: "PRD-AUTH".to_string(),
            module_code: "MOD-LOGIN".to_string(),
            type_code: "FEATURE".to_string(),
            severity_code: "HIGH".to_string(),
            priority_code: "HIGH".to_string(),
            estimated_hours: Some(4.0),
            lead_estimate_hours: None,
            assignee_user_id: None,
        },
        ProposedTask {
            title: "Original 2".to_string(),
            description: "D2".to_string(),
            product_code: "PRD-AUTH".to_string(),
            module_code: "MOD-REGISTER".to_string(),
            type_code: "FEATURE".to_string(),
            severity_code: "HIGH".to_string(),
            priority_code: "HIGH".to_string(),
            estimated_hours: Some(3.0),
            lead_estimate_hours: None,
            assignee_user_id: None,
        },
    ];

    // Frontend sends edited proposals (all rows the user edited in place)
    let edited = vec![ProposedTask {
        title: "Edited title".to_string(),
        description: "Edited desc".to_string(),
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-REGISTER".to_string(),
        type_code: "BUG".to_string(),
        severity_code: "LOW".to_string(),
        priority_code: "LOW".to_string(),
        estimated_hours: Some(2.0),
        lead_estimate_hours: None,
        assignee_user_id: None,
    }];

    let (gen_id, approved, queued) = approve_generation(user.id, "Test".to_string(), vec![], edited).await?;

    assert_eq!(approved, 1);
    assert_eq!(queued, 1);

    let generation = AiGeneration::find(gen_id).await?.expect("generation exists");
    assert_eq!(generation.approval_status.as_deref(), Some("pending_approval"));

    // The proposals column stores ALL proposals from AI (original)
    // The approved_proposals column stores the edited ones
    let saved_approved: Vec<ProposedTask> = serde_json::from_value(generation.approved_proposals.unwrap())?;
    assert_eq!(saved_approved[0].title, "Edited title");
    assert_eq!(saved_approved[0].type_code, "BUG");
    assert_eq!(saved_approved[0].priority_code, "LOW");

    // Outbox payload should use edited values
    let outbox = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_id.eq(gen_id))
        .first()
        .await?
        .expect("outbox entry exists");
    assert_eq!(outbox.payload["input"]["title"], "Edited title");
    assert_eq!(outbox.payload["input"]["priority_code"], "LOW");
    assert_eq!(outbox.payload["proposal_index"], 0);

    // Delivery reads the payload from outbox
    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");
    deliver_approval_create(outbox.id, taskmgr, &FakeCreatorCreated).await?;
    deliver_approval_assign(outbox.id, taskmgr, &FakeCreatorCreated).await?;

    let done = AiGeneration::find(gen_id).await?.expect("generation exists");
    assert_eq!(done.approval_status.as_deref(), Some("approved"));

    queue.assert_pushed_times::<ApproveAiTaskJob>(1);

    Ok(())
}

#[laravel::test]
async fn approve_rejects_empty_proposals(_app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;

    let result = approve_generation(user.id, "Test".to_string(), vec![], vec![]).await;
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("No proposals to approve"));

    Ok(())
}

#[laravel::test]
async fn approve_rejects_invalid_edited_proposal(app: Application) -> laravel::Result<()> {
    let user = create_lead_user().await;
    seed_mirror_products_and_modules().await;

    app.post("/api/ai-generations/approve")
        .acting_as(&user)
        .json(json!({ "text": "Test", "product_codes": [], "edited_proposals": [{ "title": "only title" }] }))
        .await
        .assert_unprocessable();

    Ok(())
}

/// Records the order of create/assign calls; assignment can be made to fail.
#[derive(Clone, Default)]
struct RecordingCreator {
    calls: Arc<Mutex<Vec<String>>>,
    assign_fails: Arc<AtomicBool>,
}

impl RecordingCreator {
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl TaskCreator for RecordingCreator {
    async fn create_task(
        &self,
        _taskmgr: &app::config::services::TaskMgr,
        _task: &app::integration::taskmgr::NewTask,
    ) -> CreateOutcome {
        CreateOutcome::Unreachable("Not implemented".to_string())
    }

    async fn create_general_task(
        &self,
        _taskmgr: &app::config::services::TaskMgr,
        input: &GeneralTaskInput,
    ) -> CreateOutcome {
        self.calls.lock().unwrap().push("create".to_string());
        CreateOutcome::Created(Box::new(created_task("TASK-ASSIGN-1", input)))
    }

    async fn assign_task(
        &self,
        _taskmgr: &app::config::services::TaskMgr,
        task_id: &str,
        assignee_user_id: &str,
    ) -> AssignOutcome {
        self.calls
            .lock()
            .unwrap()
            .push(format!("assign:{task_id}:{assignee_user_id}"));
        if self.assign_fails.load(Ordering::SeqCst) {
            AssignOutcome::Retry("TaskMgr assignment failed (500)".to_string())
        } else {
            AssignOutcome::Assigned(None)
        }
    }
}

fn proposal_with_assignee(assignee: Option<&str>) -> ProposedTask {
    ProposedTask {
        title: "Assigned task".to_string(),
        description: "Desc".to_string(),
        product_code: "PRD-AUTH".to_string(),
        module_code: "MOD-LOGIN".to_string(),
        type_code: "FEATURE".to_string(),
        severity_code: "HIGH".to_string(),
        priority_code: "HIGH".to_string(),
        estimated_hours: Some(4.0),
        lead_estimate_hours: None,
        assignee_user_id: assignee.map(str::to_string),
    }
}

async fn lead_with_taskmgr_id(taskmgr_user_id: Option<&str>) -> User {
    let mut user = create_lead_user().await;
    if let Some(id) = taskmgr_user_id {
        update!(user {
            taskmgr_user_id: Some(id.to_string())
        })
        .await
        .expect("taskmgr id set");
    }
    user
}

async fn approve_single(user: &User, assignee: Option<&str>) -> laravel::Result<IntegrationOutbox> {
    let (gen_id, _, _) = approve_generation(
        user.id,
        "Test".to_string(),
        vec![],
        vec![proposal_with_assignee(assignee)],
    )
    .await?;
    Ok(IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_id.eq(gen_id))
        .first()
        .await?
        .expect("outbox entry exists"))
}

#[laravel::test]
async fn approve_persists_assignee_in_generation_and_outbox(_app: Application) -> laravel::Result<()> {
    let user = lead_with_taskmgr_id(Some("tm-lead")).await;
    seed_mirror_products_and_modules().await;
    let _queue = fake();

    let outbox = approve_single(&user, Some("tm-dev-7")).await?;

    assert_eq!(outbox.payload["input"]["assignee_user_id"], "tm-dev-7");
    let generation = AiGeneration::find(outbox.entity_id).await?.expect("generation exists");
    let saved: Vec<ProposedTask> = serde_json::from_value(generation.approved_proposals.unwrap())?;
    assert_eq!(saved[0].assignee_user_id.as_deref(), Some("tm-dev-7"));

    Ok(())
}

#[laravel::test]
async fn delivery_creates_then_assigns(app: Application) -> laravel::Result<()> {
    let user = lead_with_taskmgr_id(Some("tm-lead")).await;
    seed_mirror_products_and_modules().await;
    let _queue = fake();
    let outbox = approve_single(&user, Some("tm-dev-7")).await?;
    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");
    let creator = RecordingCreator::default();

    deliver_approval_create(outbox.id, taskmgr, &creator).await?;
    deliver_approval_assign(outbox.id, taskmgr, &creator).await?;

    assert_eq!(creator.calls(), vec!["create", "assign:TASK-ASSIGN-1:tm-dev-7"]);
    let done = IntegrationOutbox::find(outbox.id).await?.expect("outbox exists");
    assert_eq!(done.status, "sent");
    assert_eq!(done.payload["task_id"], "TASK-ASSIGN-1");
    let generation = AiGeneration::find(outbox.entity_id).await?.expect("generation exists");
    assert_eq!(generation.approval_status.as_deref(), Some("approved"));

    Ok(())
}

#[laravel::test]
async fn failed_assignment_retries_only_the_assignment(app: Application) -> laravel::Result<()> {
    let user = lead_with_taskmgr_id(Some("tm-lead")).await;
    seed_mirror_products_and_modules().await;
    let _queue = fake();
    let outbox = approve_single(&user, Some("tm-dev-7")).await?;
    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");
    let creator = RecordingCreator::default();
    creator.assign_fails.store(true, Ordering::SeqCst);

    let create_result: laravel::Result<()> = deliver_approval_create(outbox.id, taskmgr, &creator).await;
    if create_result.is_ok() {
        let assign_result: laravel::Result<()> = deliver_approval_assign(outbox.id, taskmgr, &creator).await;
        assert!(assign_result.is_err());
    }

    let after_failure = IntegrationOutbox::find(outbox.id).await?.expect("outbox exists");
    assert_eq!(after_failure.status, "queued");
    assert_eq!(after_failure.attempts, 1);
    assert!(
        after_failure
            .last_error
            .as_deref()
            .unwrap_or_default()
            .contains("assignment failed")
    );
    assert!(after_failure.next_attempt_at.is_some());
    assert_eq!(after_failure.payload["task_id"], "TASK-ASSIGN-1");

    creator.assign_fails.store(false, Ordering::SeqCst);
    // Retry should only call assign (create already succeeded and task_id is in payload)
    deliver_approval_assign(outbox.id, taskmgr, &creator).await?;

    let creates = creator.calls().iter().filter(|c| *c == "create").count();
    assert_eq!(creates, 1, "create must not run again on retry");
    assert_eq!(creator.calls().len(), 3);
    let done = IntegrationOutbox::find(outbox.id).await?.expect("outbox exists");
    assert_eq!(done.status, "sent");
    assert!(done.last_error.is_none());

    let cached = app::models::TaskCache::query()
        .filter(app::models::TaskCache::external_id.eq("TASK-ASSIGN-1"))
        .count()
        .await?;
    assert_eq!(cached, 1);

    Ok(())
}

#[laravel::test]
async fn delivery_without_assignee_does_not_assign(app: Application) -> laravel::Result<()> {
    let user = lead_with_taskmgr_id(Some("tm-lead")).await;
    seed_mirror_products_and_modules().await;
    let _queue = fake();
    let outbox = approve_single(&user, None).await?;
    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");
    let creator = RecordingCreator::default();

    deliver_approval_create(outbox.id, taskmgr, &creator).await?;
    deliver_approval_assign(outbox.id, taskmgr, &creator).await?;

    assert_eq!(creator.calls(), vec!["create"]);
    let done = IntegrationOutbox::find(outbox.id).await?.expect("outbox exists");
    assert_eq!(done.status, "sent");

    Ok(())
}

#[laravel::test]
async fn delivery_skips_assignment_when_approver_has_no_taskmgr_id(app: Application) -> laravel::Result<()> {
    let user = lead_with_taskmgr_id(None).await;
    seed_mirror_products_and_modules().await;
    let _queue = fake();
    let outbox = approve_single(&user, Some("tm-dev-7")).await?;
    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");
    let creator = RecordingCreator::default();

    deliver_approval_create(outbox.id, taskmgr, &creator).await?;
    deliver_approval_assign(outbox.id, taskmgr, &creator).await?;

    assert_eq!(creator.calls(), vec!["create"]);
    let done = IntegrationOutbox::find(outbox.id).await?.expect("outbox exists");
    assert_eq!(done.status, "sent");
    let generation = AiGeneration::find(outbox.entity_id).await?.expect("generation exists");
    assert_eq!(generation.approval_status.as_deref(), Some("approved"));

    Ok(())
}

fn estimated_proposal(estimate: Option<&str>) -> ProposedTask {
    let mut proposal = proposal_with_assignee(None);
    proposal.estimated_hours = Some(40.0);
    proposal.lead_estimate_hours = estimate.map(|hours| hours.parse().expect("decimal"));
    proposal
}

async fn lead_estimates() -> Vec<TaskEstimate> {
    TaskEstimate::query()
        .filter(TaskEstimate::developer_id.eq(LEAD_SLOT))
        .get()
        .await
        .expect("estimates")
}

async fn outbox_for(generation_id: i64) -> IntegrationOutbox {
    IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_id.eq(generation_id))
        .filter(IntegrationOutbox::event_type.eq("ai.task_created"))
        .first()
        .await
        .expect("query")
        .expect("outbox")
}

#[laravel::test]
async fn lead_estimate_is_stored_once_and_only_after_the_task_exists(app: Application) -> laravel::Result<()> {
    let _queue = fake();
    let lead = create_lead_user().await;
    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");
    let (generation_id, _, _) = approve_generation(
        lead.id,
        "Test".to_string(),
        vec![],
        vec![estimated_proposal(Some("12.5"))],
    )
    .await?;
    let outbox_id = outbox_for(generation_id).await.id;

    let unreachable = deliver_approval_create(outbox_id, taskmgr, &FakeCreatorUnreachable).await;
    assert!(unreachable.is_err());
    assert!(lead_estimates().await.is_empty());

    // The queued retry creates the task; a redelivery afterwards changes nothing.
    deliver_approval_create(outbox_id, taskmgr, &FakeCreatorCreated).await?;
    deliver_approval_create(outbox_id, taskmgr, &FakeCreatorCreated).await?;

    let estimates = lead_estimates().await;
    assert_eq!(estimates.len(), 1);
    assert_eq!(estimates[0].hours.normalized().to_string(), "12.5");
    assert_eq!(
        estimates[0]
            .ai_suggested_hours
            .as_ref()
            .map(|h| h.normalized().to_string()),
        Some("40".to_string())
    );
    assert_eq!(TaskEstimateRevision::query().count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn a_cleared_lead_estimate_stores_nothing(app: Application) -> laravel::Result<()> {
    let _queue = fake();
    let lead = create_lead_user().await;
    let taskmgr = app
        .config()
        .get::<app::config::services::TaskMgr>()
        .expect("taskmgr config");
    let (generation_id, _, _) =
        approve_generation(lead.id, "Test".to_string(), vec![], vec![estimated_proposal(None)]).await?;

    deliver_approval_create(outbox_for(generation_id).await.id, taskmgr, &FakeCreatorCreated).await?;

    assert!(lead_estimates().await.is_empty());
    Ok(())
}

#[laravel::test]
async fn an_approver_without_estimate_permission_cannot_store_or_read_one(app: Application) -> laravel::Result<()> {
    let _queue = fake();
    sync_roles_and_permissions().await?;
    let user = User::factory().taskmgr("builder").create().await?;
    user.give_permission_to("products.manage").await?;

    let response: serde_json::Value = app
        .post("/api/ai-generations/approve")
        .acting_as(&user)
        .json(json!({ "text": "Test", "edited_proposals": [estimated_proposal(Some("5"))] }))
        .await
        .assert_ok()
        .json();
    let generation_id = response["generation_id"].as_i64().expect("generation id");

    let payload = outbox_for(generation_id).await.payload;
    assert_eq!(payload["lead_estimate"], json!(null));

    let status: serde_json::Value = app
        .get(format!("/api/ai-generations/{generation_id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .json();
    assert!(!status.to_string().contains("estimate"), "{status}");
    Ok(())
}

#[laravel::test]
async fn an_invalid_lead_estimate_is_rejected_on_approval(app: Application) -> laravel::Result<()> {
    let _queue = fake();
    let lead = create_lead_user().await;

    app.post("/api/ai-generations/approve")
        .acting_as(&lead)
        .json(json!({ "text": "Test", "edited_proposals": [estimated_proposal(Some("0"))] }))
        .await
        .assert_invalid(&["edited_proposals.0.lead_estimate_hours"]);
    assert_eq!(IntegrationOutbox::query().count().await?, 0);
    Ok(())
}
