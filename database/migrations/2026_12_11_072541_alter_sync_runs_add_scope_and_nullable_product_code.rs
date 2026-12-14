use laravel::db::Transaction;
use laravel::db::col;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Make product_code nullable
    tx.schema()
        .alter("sync_runs", |table| {
            table.string("product_code").nullable().change();
        })
        .await?;

    // Add scope column with default and check constraint
    tx.schema()
        .alter("sync_runs", |table| {
            table.string("scope").default("product").comment("catalog | product");
            table.index("scope");
            table.check("scope_in_catalog_or_product", col("scope").eq("catalog") | col("scope").eq("product"));
        })
        .await
}
