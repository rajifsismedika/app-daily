use laravel::model::{create, update};
use laravel::{Result, http::client};
use serde::Deserialize;

use crate::config::services::TaskMgr;
use crate::integration::taskmgr::authenticate::service_token;
use crate::models::{Module, Product, SyncRun, User};

#[derive(Debug, Deserialize)]
pub struct TaskMgrProduct {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default = "active_by_default")]
    pub active: bool,
}

fn active_by_default() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskMgrUser {
    pub id: String,
    pub display_name: String,
    pub username: String,
    pub role: String,
    pub active: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskMgrModule {
    pub code: String,
    pub name: String,
    pub product_code: String,
    #[serde(default)]
    pub parent_code: Option<String>,
    #[serde(default)]
    pub level: Option<i32>,
    pub active: bool,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

pub async fn fetch_products(taskmgr: &TaskMgr) -> Result<Vec<TaskMgrProduct>> {
    let token = service_token(taskmgr).await?;
    let url = format!("{}/api/v1/master/products", taskmgr.base_url.trim_end_matches('/'));

    let response = client::get(&url)
        .token(&token)
        .await
        .map_err(|_| laravel::Error::msg("Failed to connect to TaskMgr"))?;

    if !response.successful() {
        let status = response.status();
        return Err(laravel::Error::msg(format!("TaskMgr products API failed: {status}")));
    }

    let products: Vec<TaskMgrProduct> = response.json()?;

    Ok(products)
}

/// Mirror the TaskMgr product master into `products`, keyed by `code`.
///
/// `category` stays untouched: TaskMgr has no category field, so the column keeps its NULL.
pub async fn upsert_products(products: Vec<TaskMgrProduct>, sync_run_id: i64) -> Result<(i64, i64)> {
    let mut upserted = 0;
    let fetched = products.len() as i64;

    for product in products {
        let existing = Product::query()
            .filter(Product::product_code.eq(&product.code))
            .first()
            .await?;

        if let Some(mut row) = existing {
            update!(row { name: product.name }).await?;
        } else {
            create!(Product {
                product_code: product.code,
                name: product.name,
                category: None,
                is_synced: false,
                last_synced_at: None,
            })
            .await?;
        }
        upserted += 1;
    }

    laravel::db::query!(
        "UPDATE sync_runs SET fetched_count = {fetched}, upserted_count = {upserted} WHERE id = {sync_run_id}"
    )
    .update()
    .await?;

    Ok((fetched, upserted))
}

/// Fetch master users from TaskMgr.
pub async fn fetch_users(taskmgr: &TaskMgr) -> Result<Vec<TaskMgrUser>> {
    let token = service_token(taskmgr).await?;
    let url = format!("{}/api/v1/master/users", taskmgr.base_url.trim_end_matches('/'));

    let response = client::get(&url)
        .token(&token)
        .await
        .map_err(|_| laravel::Error::msg("Failed to connect to TaskMgr"))?;

    if !response.successful() {
        let status = response.status();
        return Err(laravel::Error::msg(format!("TaskMgr users API failed: {status}")));
    }

    let users: Vec<TaskMgrUser> = response.json()?;
    Ok(users)
}

/// Upsert TaskMgr users into local `users` table, keyed by `taskmgr_user_id`.
/// Only active TaskMgr users are processed.
/// Returns (created_count, updated_count).
pub async fn upsert_users(users: Vec<TaskMgrUser>) -> Result<(usize, usize)> {
    let mut created = 0;
    let mut updated = 0;

    for user in users {
        if !user.active {
            continue;
        }

        let existing = User::query().filter(User::taskmgr_user_id.eq(&user.id)).first().await?;

        if let Some(mut row) = existing {
            // Update username if changed, but don't overwrite name if already set manually
            update!(row {
                taskmgr_username: Some(user.username.clone()),
            })
            .await?;
            updated += 1;
        } else {
            let name = if user.display_name.is_empty() {
                user.username.clone()
            } else {
                user.display_name
            };
            let email = format!("{}@taskmgr.local", user.username);

            create!(User {
                name,
                email,
                email_verified_at: laravel::now(),
                password: "password", // Placeholder, will be replaced on first login
                taskmgr_username: Some(user.username),
                taskmgr_user_id: Some(user.id),
                level: "senior".to_string(), // Default level
            })
            .await?;
            created += 1;
        }
    }

    Ok((created, updated))
}

/// Pull master users from TaskMgr and upsert into local `users`.
/// Returns (created_count, updated_count).
pub async fn pull_master_users(taskmgr: &TaskMgr) -> Result<(usize, usize)> {
    let users = fetch_users(taskmgr).await?;
    upsert_users(users).await
}

/// Pull master products from TaskMgr, upsert into local `products`, and record a catalog sync run.
///
/// Returns (fetched_count, upserted_count).
pub async fn pull_master_products(taskmgr: &TaskMgr) -> Result<(i64, i64)> {
    // Create a catalog sync run
    let run = SyncRun::create()
        .product_code(None::<String>)
        .scope("catalog".to_string())
        .status("running".to_string())
        .fetched_count(0)
        .upserted_count(0)
        .started_at(laravel::now())
        .await?;

    // Fetch products from TaskMgr
    let products = fetch_products(taskmgr).await?;

    // Upsert products and update sync run with counts
    let (fetched, upserted) = upsert_products(products, run.id).await?;

    // Finish the sync run
    let now = laravel::now();
    laravel::db::query!(
        "UPDATE sync_runs SET status = 'success', finished_at = {now}, updated_at = {now} WHERE id = {run.id}"
    )
    .update()
    .await?;

    Ok((fetched, upserted))
}

pub async fn start_sync_run(product_code: &str) -> Result<SyncRun> {
    let run = SyncRun::create()
        .product_code(product_code.to_string())
        .scope("product".to_string())
        .status("running".to_string())
        .fetched_count(0)
        .upserted_count(0)
        .started_at(laravel::now())
        .await?;

    Ok(run)
}

pub async fn finish_sync_run(sync_run_id: i64, status: &str, error_message: Option<String>) -> Result<()> {
    let now = laravel::now();
    laravel::db::query!(
        "UPDATE sync_runs SET status = {status}, finished_at = {now}, error_message = {error_message}, updated_at = {now} WHERE id = {sync_run_id}"
    )
    .update()
    .await?;

    if status == "success"
        && let Some(Some(product_code)) = SyncRun::query()
            .filter(SyncRun::id.eq(sync_run_id))
            .first()
            .await?
            .map(|r| r.product_code)
    {
        laravel::db::query!(
            "UPDATE products SET last_synced_at = {now}, updated_at = {now} WHERE product_code = {product_code}"
        )
        .update()
        .await?;
    }

    Ok(())
}

/// Fetch master modules from TaskMgr.
pub async fn fetch_modules(taskmgr: &TaskMgr) -> Result<Vec<TaskMgrModule>> {
    let token = service_token(taskmgr).await?;
    let url = format!("{}/api/v1/master/modules", taskmgr.base_url.trim_end_matches('/'));

    let response = client::get(&url)
        .token(&token)
        .await
        .map_err(|_| laravel::Error::msg("Failed to connect to TaskMgr"))?;

    if !response.successful() {
        let status = response.status();
        return Err(laravel::Error::msg(format!("TaskMgr modules API failed: {status}")));
    }

    let modules: Vec<TaskMgrModule> = response.json()?;

    Ok(modules)
}

/// Mirror the TaskMgr module master into `modules`, keyed by `code`.
/// Does not delete rows absent from the response.
pub async fn upsert_modules(modules: Vec<TaskMgrModule>) -> Result<(i64, i64)> {
    let mut upserted = 0;
    let fetched = modules.len() as i64;

    for module in modules {
        let existing = Module::query().filter(Module::code.eq(&module.code)).first().await?;

        let parent_code = module.parent_code.filter(|s| !s.is_empty());

        if let Some(mut row) = existing {
            update!(row {
                name: module.name,
                product_code: module.product_code,
                parent_code,
                level: module.level,
                is_active: module.active,
            })
            .await?;
        } else {
            create!(Module {
                code: module.code,
                name: module.name,
                product_code: module.product_code,
                parent_code,
                level: module.level,
                is_active: module.active,
            })
            .await?;
        }
        upserted += 1;
    }

    Ok((fetched, upserted))
}

/// Pull master modules from TaskMgr and upsert into local `modules`.
/// Returns (fetched_count, upserted_count).
pub async fn pull_master_modules(taskmgr: &TaskMgr) -> Result<(i64, i64)> {
    let modules = fetch_modules(taskmgr).await?;
    upsert_modules(modules).await
}
