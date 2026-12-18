use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tasks_cache", |table| {
            table
                .timestamp("reported_at")
                .nullable()
                .comment("Tanggal dilaporkan di TaskMgr");
        })
        .await
}
