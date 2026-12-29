//! Handlers for AI configuration and task generation.

use crate::actions::ai::{generate_tasks, get_or_create_ai_config, save_ai_config, test_connection};
use crate::actions::ai_generation::approve_generation;
use crate::integration::ai::ProposedTask;
use crate::models::{AiGeneration, IntegrationOutbox, Module, Product, TaskEstimatePolicy, User};
use laravel::auth::{Access, Authenticated, policy};
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::routing::Params;
use laravel::validation::Valid;
use spatie_permission::permission_to;

pub struct AiPolicy;

#[policy]
impl AiPolicy {
    /// Lead-only access for AI settings (reuses products.manage permission).
    pub async fn manage(user: &crate::models::User) -> Access {
        let can = user.can(permission_to("products.manage"), ()).await.unwrap_or(false);
        if can {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

/// Input for saving AI configuration.
#[laravel::input]
#[validate(authorize(AiPolicy::manage))]
pub struct SaveAiConfigInput {
    #[validate(required, url)]
    pub base_url: String,
    #[validate(required, min_length(10))]
    pub api_key: String,
    #[validate(required, min_length(1))]
    pub model: String,
}

/// Input for testing AI connection.
#[laravel::input]
#[validate(authorize(AiPolicy::manage))]
pub struct TestAiConnectionInput {}

/// Input for generating AI tasks.
#[laravel::input]
#[validate(authorize(AiPolicy::manage))]
pub struct GenerateAiTasksInput {
    #[validate(required, min_length(20), max_length(60000), label = "deskripsi tugas")]
    pub text: String,
    #[serde(default)]
    #[validate(max_items(50), each(max_length(64)))]
    pub product_codes: Vec<String>,
}

/// GET /ai/settings - Show AI configuration page.
pub async fn settings(user: Authenticated<User>) -> laravel::Result<Page> {
    user.authorize(AiPolicy::manage, ()).await?;

    let config = get_or_create_ai_config(user.id).await?;
    let masked_key = config.masked_api_key().unwrap_or_else(|_| "••••••••".to_string());

    head::merge(Head::new().title("Pengaturan AI"));

    Ok(inertia::render(
        "Ai/Settings",
        props! {
            config => serde_json::json!({
                "id": config.id,
                "base_url": config.base_url,
                "model": config.model,
                "is_active": config.is_active,
                "masked_api_key": masked_key,
            }),
        },
    ))
}

/// POST /ai/settings - Save AI configuration.
pub async fn save_settings(user: Authenticated<User>, form: Valid<SaveAiConfigInput>) -> laravel::Result<Redirect> {
    user.authorize(AiPolicy::manage, ()).await?;

    let input = form.into_inner();
    save_ai_config(user.id, input.base_url, input.api_key, input.model).await?;

    Ok(Redirect::back().with("success", "Konfigurasi AI disimpan."))
}

/// POST /ai/test - Test AI connection.
pub async fn test_connection_handler(
    user: Authenticated<User>,
    _form: Valid<TestAiConnectionInput>,
) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(AiPolicy::manage, ()).await?;

    match test_connection(user.id).await {
        Ok((via, models)) => Ok(Json(serde_json::json!({
            "ok": true,
            "via": via,
            "models": models,
            "count": models.len(),
        }))),
        Err(e) => Ok(Json(serde_json::json!({
            "ok": false,
            "error": e.to_string(),
        }))),
    }
}

/// POST /api/ai-tasks - Generate proposed tasks from text (synchronous, nothing persisted).
pub async fn generate_tasks_handler(
    user: Authenticated<User>,
    form: Valid<GenerateAiTasksInput>,
) -> laravel::Result<Json<serde_json::Value>> {
    let input = form.into_inner();
    let mut proposals = generate_tasks(user.id, input.text, input.product_codes).await?;
    if !user.can(TaskEstimatePolicy::manage, ()).await? {
        strip_estimates(&mut proposals);
    }

    Ok(Json(serde_json::json!({ "ok": true, "proposals": proposals })))
}

/// GET /api/ai-generations/{id} - Poll approval progress (owner only).
pub async fn generation_status(
    user: Authenticated<User>,
    Params(id): Params<i64>,
) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(AiPolicy::manage, ()).await?;

    let generation = AiGeneration::find(id)
        .await?
        .filter(|g| g.user_id == user.id)
        .ok_or_else(|| laravel::abort(404))?;

    let outbox = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq("ai_generation"))
        .filter(IntegrationOutbox::entity_id.eq(id))
        .order_by(IntegrationOutbox::id)
        .get()
        .await?;
    let can_estimate = user.can(TaskEstimatePolicy::manage, ()).await?;
    let visible = |mut proposals: Option<serde_json::Value>| {
        if !can_estimate && let Some(rows) = proposals.as_mut().and_then(serde_json::Value::as_array_mut) {
            for row in rows.iter_mut().filter_map(serde_json::Value::as_object_mut) {
                row.remove("estimated_hours");
                row.remove("lead_estimate_hours");
            }
        }
        proposals
    };
    let items = outbox
        .iter()
        .map(|o| {
            serde_json::json!({
                "index": o.payload["proposal_index"],
                "status": o.status,
                "task_id": o.payload["task_id"],
                "error": o.last_error,
            })
        })
        .collect::<Vec<_>>();

    Ok(Json(serde_json::json!({
        "id": generation.id,
        "status": generation.status,
        "approval_status": generation.approval_status,
        "proposals": visible(generation.proposals),
        "approved_proposals": visible(generation.approved_proposals),
        "items": items,
        "error": generation.error,
        "created_at": generation.created_at,
        "updated_at": generation.updated_at,
    })))
}

/// Input for approving AI generation proposals (all rows, edited in place by the lead).
#[laravel::input]
#[validate(authorize(AiPolicy::manage))]
pub struct ApproveGenerationInput {
    #[validate(required, max_length(60000))]
    pub text: String,
    #[serde(default)]
    #[validate(max_items(50), each(max_length(64)))]
    pub product_codes: Vec<String>,
    #[validate(required, min_items(1), max_items(100))]
    pub edited_proposals: Vec<ProposedTask>,
}

/// POST /api/ai-generations/approve - Record the generation and queue TaskMgr creation (Lead only).
pub async fn approve_generation_handler(
    user: Authenticated<User>,
    form: Valid<ApproveGenerationInput>,
) -> laravel::Result<Json<serde_json::Value>> {
    let mut input = form.into_inner();
    if !user.can(TaskEstimatePolicy::manage, ()).await? {
        strip_estimates(&mut input.edited_proposals);
    }
    let (generation_id, approved, queued) =
        approve_generation(user.id, input.text, input.product_codes, input.edited_proposals).await?;

    Ok(Json(serde_json::json!({
        "ok": true,
        "generation_id": generation_id,
        "approved": approved,
        "queued": queued,
    })))
}

fn strip_estimates(proposals: &mut [ProposedTask]) {
    for proposal in proposals {
        proposal.estimated_hours = None;
        proposal.lead_estimate_hours = None;
    }
}

/// GET /ai/tasks - Show AI Task Builder page (Lead only).
pub async fn tasks_page(user: Authenticated<User>) -> laravel::Result<Page> {
    user.authorize(AiPolicy::manage, ()).await?;

    // Load active products from mirror
    let products = Product::query()
        .filter(Product::is_synced.eq(true))
        .order_by(Product::name)
        .order_by(Product::id)
        .get()
        .await?;

    // Load active modules from mirror
    let modules = Module::query()
        .filter(Module::is_active.eq(true))
        .order_by(Module::product_code)
        .order_by(Module::code)
        .get()
        .await?;

    // Group modules by product_code for typeahead
    let modules_by_product: std::collections::HashMap<String, Vec<_>> =
        modules
            .into_iter()
            .fold(std::collections::HashMap::new(), |mut acc, m| {
                acc.entry(m.product_code.clone()).or_default().push(m);
                acc
            });

    let assignees = User::query()
        .filter(User::left_at.is_null())
        .filter(User::taskmgr_user_id.is_not_null())
        .order_by(User::name)
        .order_by(User::id)
        .get()
        .await?;

    let can_manage_estimates = user.can(TaskEstimatePolicy::manage, ()).await?;

    head::merge(Head::new().title("AI Task Builder"));

    Ok(inertia::render(
        "Ai/Tasks",
        props! {
            can_manage_estimates,
            products => products
                .into_iter()
                .map(|p| serde_json::json!({
                    "code": p.product_code,
                    "name": p.name,
                }))
                .collect::<Vec<_>>(),
            assignees => assignees
                .into_iter()
                .filter_map(|u| u.taskmgr_user_id.map(|id| serde_json::json!({ "id": id, "name": u.name })))
                .collect::<Vec<_>>(),
            modulesByProduct => modules_by_product
                .into_iter()
                .map(|(product_code, mods)| (
                    product_code,
                    mods.into_iter()
                        .map(|m| serde_json::json!({
                            "code": m.code,
                            "name": m.name,
                        }))
                        .collect::<Vec<_>>()
                ))
                .collect::<std::collections::HashMap<_, _>>(),
        },
    ))
}
