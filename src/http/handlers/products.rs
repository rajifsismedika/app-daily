use crate::actions::sync::SyncProductJob;
use crate::actions::task_actions::{TaskAction, flash_message, perform_task_action, queued_actions};
use crate::actions::taskmgr::{pull_master_modules, pull_master_products, start_sync_run};
use crate::config::services::TaskMgr;
use crate::models::{Product, SyncRun, TaskCache, User};
use laravel::auth::{Access, policy};
use laravel::config::Section;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::routing::Params;
use laravel::validation::Valid;
use spatie_permission::permission_to;

pub struct ProductPolicy;

#[policy]
impl ProductPolicy {
    pub async fn manage(user: &crate::models::User) -> Access {
        let can = user.can(permission_to("products.manage"), ()).await.unwrap_or(false);
        if can {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    /// Syncing the selected products from `/tasks` needs only `products.sync`, which Anggota hold too.
    pub async fn sync(user: &crate::models::User) -> Access {
        let can = user.can(permission_to("products.sync"), ()).await.unwrap_or(false);
        if can {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[laravel::input]
#[validate(authorize(ProductPolicy::manage))]
pub struct SyncProductInput {
    pub product_code: String,
}

#[laravel::input]
#[validate(authorize(ProductPolicy::manage))]
pub struct ToggleSyncInput {
    pub product_code: String,
    pub is_synced: bool,
}

#[laravel::input]
#[validate(authorize(ProductPolicy::manage))]
pub struct PullMasterInput {}

#[laravel::input]
#[validate(authorize(ProductPolicy::manage))]
pub struct PullModulesInput {}

#[laravel::input]
#[validate(authorize(ProductPolicy::sync))]
pub struct BatchSyncInput {
    pub product_codes: Vec<String>,
}

pub async fn index(user: laravel::auth::Authenticated<crate::models::User>) -> laravel::Result<Page> {
    let can_manage_products = user.can(permission_to("products.manage"), ()).await.unwrap_or(false);

    if !can_manage_products {
        return Err(laravel::Error::msg("403"));
    }

    let products = Product::query().order_by(Product::name).get().await?;

    // Add modules count to each product
    let product_codes: Vec<String> = products.iter().map(|p| p.product_code.clone()).collect();
    let modules_counts = if !product_codes.is_empty() {
        crate::models::Module::query()
            .filter(crate::models::Module::product_code.is_in(product_codes))
            .filter(crate::models::Module::is_active.eq(true))
            .get()
            .await?
            .into_iter()
            .fold(std::collections::HashMap::new(), |mut acc, m| {
                *acc.entry(m.product_code).or_insert(0) += 1;
                acc
            })
    } else {
        std::collections::HashMap::new()
    };

    // Convert to props with modules_count
    let products_with_modules: Vec<serde_json::Value> = products
        .into_iter()
        .map(|p| {
            let count = modules_counts.get(&p.product_code).copied().unwrap_or(0);
            serde_json::json!({
                "id": p.id,
                "product_code": p.product_code,
                "name": p.name,
                "category": p.category,
                "is_synced": p.is_synced,
                "last_synced_at": p.last_synced_at,
                "modules_count": count,
            })
        })
        .collect();

    head::merge(Head::new().title("Produk"));

    // Get last catalog sync run for the banner
    let last_catalog_sync = SyncRun::query()
        .filter(SyncRun::scope.eq("catalog"))
        .order_by(SyncRun::finished_at.desc())
        .order_by(SyncRun::id.desc())
        .first()
        .await?;

    Ok(inertia::render(
        "Products/Index",
        props! { products => products_with_modules, last_catalog_sync },
    ))
}

pub async fn pull_master(
    taskmgr: Section<crate::config::services::TaskMgr>,
    Valid(_input): Valid<PullMasterInput>,
) -> laravel::Result<Redirect> {
    let (fetched, upserted) = pull_master_products(&taskmgr).await?;
    let (_modules_fetched, modules_upserted) = pull_master_modules(&taskmgr).await?;

    Ok(Redirect::back().with(
        "success",
        format!("Berhasil menarik {fetched} produk, {upserted} disimpan, {modules_upserted} modul disimpan."),
    ))
}

/// Modules are master data: they are not part of the per-product task sync, so they get their own pull.
pub async fn pull_modules(
    taskmgr: Section<crate::config::services::TaskMgr>,
    Valid(_input): Valid<PullModulesInput>,
) -> laravel::Result<Redirect> {
    let (fetched, upserted) = pull_master_modules(&taskmgr).await?;

    Ok(Redirect::back().with(
        "success",
        format!("Berhasil menarik {fetched} modul dari TaskMgr, {upserted} disimpan."),
    ))
}

pub async fn sync(Valid(input): Valid<SyncProductInput>) -> laravel::Result<Redirect> {
    let product_code = input.product_code;

    start_sync_run(&product_code).await?;

    SyncProductJob {
        product_code: product_code.clone(),
    }
    .dispatch()
    .await?;

    Ok(Redirect::back())
}

pub async fn batch_sync(Valid(input): Valid<BatchSyncInput>) -> laravel::Result<Redirect> {
    let product_codes = input.product_codes;

    if product_codes.is_empty() {
        return Ok(Redirect::back().with("error", "Tidak ada produk yang dipilih."));
    }

    let count = product_codes.len();

    for product_code in &product_codes {
        start_sync_run(product_code).await?;

        SyncProductJob {
            product_code: product_code.clone(),
        }
        .dispatch()
        .await?;
    }

    Ok(Redirect::back().with("success", format!("Memulai sinkronisasi untuk {} produk.", count)))
}

pub async fn toggle_sync(Valid(input): Valid<ToggleSyncInput>) -> laravel::Result<Redirect> {
    let product_code = input.product_code.clone();
    let is_synced = input.is_synced;
    let now = laravel::now();

    // Fetch current state to detect transition
    let current = Product::query()
        .filter(Product::product_code.eq(&product_code))
        .first()
        .await?;

    let was_synced = current.map(|p| p.is_synced).unwrap_or(false);

    // Update the is_synced flag
    laravel::db::query!(
        "UPDATE products SET is_synced = {is_synced}, updated_at = {now} WHERE product_code = {product_code}"
    )
    .update()
    .await?;

    // If enabling sync (was false, now true), start a sync run and dispatch job
    if !was_synced && is_synced {
        start_sync_run(&product_code).await?;

        SyncProductJob {
            product_code: product_code.clone(),
        }
        .dispatch()
        .await?;
    }
    // If disabling sync (was true, now false), future syncs stop automatically
    // because SyncAllProductsJob only picks products with is_synced = true.
    // Existing task_cache data is preserved.

    Ok(Redirect::back())
}

/// Resolve TaskMgr user IDs to employee names from local users table.
async fn resolve_assignee_names(tasks: &[TaskCache]) -> laravel::Result<Vec<serde_json::Value>> {
    // Collect all unique TaskMgr user IDs from tasks
    let mut user_ids = std::collections::HashSet::new();
    for task in tasks {
        if let Some(id) = &task.taken_by_user_id {
            user_ids.insert(id.clone());
        }
        if let Some(id) = &task.pre_assigned_user_id {
            user_ids.insert(id.clone());
        }
    }

    // Batch fetch names from users table
    let mut name_map = std::collections::HashMap::new();
    if !user_ids.is_empty() {
        let users = User::query()
            .filter(User::taskmgr_user_id.is_in(user_ids.into_iter().collect::<Vec<_>>()))
            .get()
            .await?;
        for user in users {
            if let Some(tm_id) = user.taskmgr_user_id {
                name_map.insert(tm_id, user.name);
            }
        }
    }

    // Build enriched task objects with assignee names
    let mut enriched = Vec::with_capacity(tasks.len());
    for task in tasks {
        let taken_name = task.taken_by_user_id.as_ref().and_then(|id| name_map.get(id).cloned());
        let pre_name = task
            .pre_assigned_user_id
            .as_ref()
            .and_then(|id| name_map.get(id).cloned());

        let assignee_name = taken_name
            .clone()
            .or_else(|| pre_name.clone())
            .unwrap_or_else(|| "Unassigned".to_string());

        enriched.push(serde_json::json!({
            "id": task.id,
            "external_id": task.external_id,
            "title": task.title,
            "product_code": task.product_code,
            "module_code": task.module_code,
            "type_code": task.type_code,
            "severity_code": task.severity_code,
            "status": task.status,
            "pre_assigned_user_id": task.pre_assigned_user_id,
            "taken_by_user_id": task.taken_by_user_id,
            "assignee_name": assignee_name,
            "taken_by_name": taken_name,
            "pre_assigned_name": pre_name,
            "dev_done_at": task.dev_done_at,
            "qc_done_at": task.qc_done_at,
            "created_at": task.created_at,
            "reported_at": task.reported_at,
            "updated_at": task.updated_at,
            "synced_at": task.synced_at,
            "parent_external_id": task.parent_external_id,
            "is_subtask": task.is_subtask,
            "blocked": task.blocked,
        }));
    }
    Ok(enriched)
}

pub async fn tasks(
    user: laravel::auth::Authenticated<crate::models::User>,
    Params(product_code): Params<String>,
) -> laravel::Result<Page> {
    // Members can search tasks from synced products but cannot access Products page.
    let product = Product::query()
        .filter(Product::product_code.eq(&product_code))
        .first()
        .await?;
    let tasks = TaskCache::query()
        .filter(TaskCache::product_code.eq(&product_code))
        .order_by(TaskCache::dev_done_at.desc())
        .order_by(TaskCache::created_at.desc())
        .get()
        .await?;

    // Resolve assignee names from users table
    let enriched_tasks = resolve_assignee_names(&tasks).await?;

    // Sync runs history for this product (scope = 'product')
    let sync_runs = SyncRun::query()
        .filter(SyncRun::product_code.eq(&product_code))
        .filter(SyncRun::scope.eq("product"))
        .order_by(SyncRun::started_at.desc())
        .order_by(SyncRun::id.desc())
        .get()
        .await?;

    let task_actions = queued_actions(&tasks).await?;
    let worklog_entries = crate::http::handlers::worklogs::recent_entries(&user).await?;
    let worklog_session = crate::http::handlers::worklogs::session_ready(&user).await?;

    Ok(inertia::render(
        "Products/Tasks",
        props! {
            product,
            tasks => enriched_tasks,
            sync_runs,
            task_actions,
            worklogs => worklog_entries,
            worklog_session,
        },
    ))
}

#[laravel::input]
#[validate(authorize(ProductPolicy::manage))]
pub struct TaskActionInput {
    pub external_id: String,
}

pub async fn take(
    user: laravel::auth::Authenticated<crate::models::User>,
    taskmgr: Section<TaskMgr>,
    Valid(input): Valid<TaskActionInput>,
) -> laravel::Result<Redirect> {
    let task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(&input.external_id))
        .first()
        .await?;

    let task = task.ok_or_else(|| laravel::Error::msg("Task tidak ditemukan"))?;

    let action = TaskAction::Take;
    let outcome = perform_task_action(&user, &task, action.clone(), &taskmgr).await?;
    let (key, message) = flash_message(&action, &outcome);
    Ok(Redirect::back().with(key, message))
}

pub async fn dev_done(
    user: laravel::auth::Authenticated<crate::models::User>,
    taskmgr: Section<TaskMgr>,
    Valid(input): Valid<TaskActionInput>,
) -> laravel::Result<Redirect> {
    let task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(&input.external_id))
        .first()
        .await?;

    let task = task.ok_or_else(|| laravel::Error::msg("Task tidak ditemukan"))?;

    let action = TaskAction::DevDone;
    let outcome = perform_task_action(&user, &task, action.clone(), &taskmgr).await?;
    let (key, message) = flash_message(&action, &outcome);
    Ok(Redirect::back().with(key, message))
}
