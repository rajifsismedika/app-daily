use crate::actions::taskmgr::{pull_master_modules, pull_master_products};
use crate::config::services::TaskMgr;
use laravel::config::Section;
use laravel::console::{Console, command};

/// Refresh the local product and module mirrors from TaskMgr's master lists.
///
/// AI task generation resolves product and module codes from this mirror, so an empty `modules`
/// table blocks generation until this runs.
#[command("taskmgr:pull-master")]
pub async fn pull_master(taskmgr: Section<TaskMgr>, console: &mut Console) -> laravel::Result<u8> {
    let (products_fetched, products_upserted) = pull_master_products(&taskmgr).await?;
    console.info(format!(
        "Master produk ditarik: {products_fetched} diambil, {products_upserted} disimpan."
    ));

    let (modules_fetched, modules_upserted) = pull_master_modules(&taskmgr).await?;
    console.info(format!(
        "Master modul ditarik: {modules_fetched} diambil, {modules_upserted} disimpan."
    ));

    Ok(0)
}
