use crate::actions::taskmgr::{finish_sync_run, start_sync_run, sync_product_tasks};
use crate::config::services::TaskMgr;
use crate::models::Product;
use laravel::config::Section;
use laravel::{Result, queue::job};
use serde::{Deserialize, Serialize};
use tracing::{error, info};

#[derive(Debug, Serialize, Deserialize, laravel::queue::Queueable)]
pub struct SyncProductJob {
    pub product_code: String,
}

#[job(queue = "sync", tries = 3, backoff = [30.seconds()], timeout = 2.minutes())]
impl SyncProductJob {
    async fn handle(self, taskmgr: Section<TaskMgr>) -> Result<()> {
        // Section implements Deref, so we can access fields directly
        let services = taskmgr;

        // Start sync run
        let sync_run = start_sync_run(&self.product_code).await?;
        info!(product_code = %self.product_code, sync_run_id = sync_run.id, "Started sync run");

        // Perform sync
        match sync_product_tasks(services, &self.product_code).await {
            Ok((fetched, upserted)) => {
                // Update product is_synced = true
                let now = laravel::now();
                let product_code = self.product_code.clone();
                laravel::db::query!(
                    "UPDATE products SET is_synced = true, updated_at = {now} WHERE product_code = {product_code}"
                )
                .update()
                .await?;

                finish_sync_run(sync_run.id, "success", None).await?;
                info!(product_code = %self.product_code, fetched, upserted, "Sync completed");
            }
            Err(e) => {
                finish_sync_run(sync_run.id, "failed", Some(e.to_string())).await?;
                error!(product_code = %self.product_code, error = %e, "Sync failed");
                return Err(e);
            }
        }

        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize, laravel::queue::Queueable)]
pub struct SyncAllProductsJob;

#[job(queue = "sync", tries = 1, backoff = [60.seconds()], timeout = 5.minutes())]
impl SyncAllProductsJob {
    async fn handle(self) -> Result<()> {
        let products = Product::query().filter(Product::is_synced.eq(true)).get().await?;

        info!(count = products.len(), "Queueing sync for all synced products");

        for p in products {
            SyncProductJob {
                product_code: p.product_code,
            }
            .dispatch()
            .await?;
        }

        Ok(())
    }
}
