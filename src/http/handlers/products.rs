use crate::actions::sync::SyncProductJob;
use crate::actions::task_actions::{TaskAction, queue_task_action, queued_actions};
use crate::actions::taskmgr::{pull_master_products, start_sync_run};
use crate::models::{Product, SyncRun, TaskCache};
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
pub struct BatchSyncInput {
    pub product_codes: Vec<String>,
}

pub async fn index(user: laravel::auth::Authenticated<crate::models::User>) -> laravel::Result<Page> {
    let can_manage_products = user.can(permission_to("products.manage"), ()).await.unwrap_or(false);

    if !can_manage_products {
        return Err(laravel::Error::msg("403"));
    }

    let products = Product::query().order_by(Product::name).get().await?;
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
        props! { products, last_catalog_sync },
    ))
}

pub async fn pull_master(
    taskmgr: Section<crate::config::services::TaskMgr>,
    Valid(_input): Valid<PullMasterInput>,
) -> laravel::Result<Redirect> {
    let (fetched, upserted) = pull_master_products(&taskmgr).await?;

    Ok(Redirect::back().with(
        "success",
        format!("Berhasil menarik {fetched} produk, {upserted} disimpan."),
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
            tasks,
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
    Valid(input): Valid<TaskActionInput>,
) -> laravel::Result<Redirect> {
    let task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(&input.external_id))
        .first()
        .await?;

    let task = task.ok_or_else(|| laravel::Error::msg("Task tidak ditemukan"))?;

    match queue_task_action(&user, &task, TaskAction::Take).await {
        Ok(_) => Ok(Redirect::back().with("success", "Permintaan ambil task dikirim ke TaskMgr")),
        Err(error) => Ok(Redirect::back().with("error", error.to_string())),
    }
}

pub async fn dev_done(
    user: laravel::auth::Authenticated<crate::models::User>,
    Valid(input): Valid<TaskActionInput>,
) -> laravel::Result<Redirect> {
    let task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(&input.external_id))
        .first()
        .await?;

    let task = task.ok_or_else(|| laravel::Error::msg("Task tidak ditemukan"))?;

    match queue_task_action(&user, &task, TaskAction::DevDone).await {
        Ok(_) => Ok(Redirect::back().with("success", "Permintaan Dev Done dikirim ke TaskMgr")),
        Err(error) => Ok(Redirect::back().with("error", error.to_string())),
    }
}
