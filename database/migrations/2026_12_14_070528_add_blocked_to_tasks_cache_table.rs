use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tasks_cache", |table| {
            table.boolean("blocked").default(false).comment("Manual flag: task is blocked / perlu follow-up");
        })
        .await
}
