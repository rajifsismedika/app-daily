use crate::config::services::TaskMgr;
use crate::models::{Product, SyncRun};
use laravel::config::Section;
use laravel::{Result, http::client};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct TaskMgrProduct {
    #[serde(rename = "productCode")]
    pub product_code: String,
    pub name: String,
    #[serde(rename = "category")]
    pub category: Option<String>,
}

pub async fn fetch_products(taskmgr: Section<TaskMgr>) -> Result<Vec<TaskMgrProduct>> {
    let url = format!("{}/api/v1/master/products", taskmgr.base_url.trim_end_matches('/'));

    let auth_header = format!("Bearer {}", taskmgr.api_token);
    let response = match client::get(&url).header("Authorization", &auth_header).await {
        Ok(response) => response,
        Err(_) => return Err(laravel::Error::msg("Failed to connect to TaskMgr")),
    };

    if !response.successful() {
        let status = response.status();
        let text = response.text().to_string();
        return Err(laravel::Error::msg(format!(
            "TaskMgr products API failed: {} {}",
            status, text
        )));
    }

    let products: Result<Vec<TaskMgrProduct>, _> = response.json();
    Ok(products?)
}

pub async fn upsert_products(products: Vec<TaskMgrProduct>, sync_run_id: i64) -> Result<(i64, i64)> {
    let mut upserted = 0;
    let fetched = products.len() as i64;

    for p in products {
        let existing = Product::query()
            .filter(Product::product_code.eq(&p.product_code))
            .first()
            .await?;

        if let Some(mut prod) = existing {
            prod.name = p.name;
            prod.category = p.category;
            prod.updated_at = laravel::now().into();
            prod.update().await?;
        } else {
            let product_code = p.product_code.clone();
            let name = p.name.clone();
            let category = p.category.clone();
            let now = laravel::now();
            laravel::db::query!(
                "INSERT INTO products (product_code, name, category, is_synced, created_at, updated_at)
                 VALUES ({product_code}, {name}, {category}, false, {now}, {now})"
            )
            .update()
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

pub async fn start_sync_run(product_code: &str) -> Result<SyncRun> {
    let run = SyncRun::create()
        .product_code(product_code.to_string())
        .status("running".to_string())
        .fetched_count(0)
        .upserted_count(0)
        .started_at(laravel::now())
        .created_at(laravel::now())
        .updated_at(laravel::now())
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

    if status == "success" {
        // Update product last_synced_at
        let run = SyncRun::query().filter(SyncRun::id.eq(sync_run_id)).first().await?;
        if let Some(r) = run {
            let now = laravel::now();
            let product_code = r.product_code.clone();
            laravel::db::query!(
                "UPDATE products SET last_synced_at = {now}, updated_at = {now} WHERE product_code = {product_code}"
            )
            .update()
            .await?;
        }
    }
    Ok(())
}
