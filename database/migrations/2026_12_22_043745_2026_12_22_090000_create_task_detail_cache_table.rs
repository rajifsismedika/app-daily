use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("task_detail_cache", |table| {
            table.id();
            table.string("system").default("taskmgr");
            table.string("external_id");
            table.json("task");
            table.json("discussion");
            table.timestamp("fetched_at");
            table.timestamps();

            table.unique(["system", "external_id"]);
            table.index("system");
            table.index("external_id");
        })
        .await
}