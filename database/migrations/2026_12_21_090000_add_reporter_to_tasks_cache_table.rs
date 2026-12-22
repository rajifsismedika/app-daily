use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tasks_cache", |table| {
            table
                .text("reported_by_user_id")
                .nullable()
                .comment("User ID TaskMgr pelapor");
            table
                .text("reported_by_name")
                .nullable()
                .comment("Nama pelapor dari TaskMgr, cadangan jika bukan user lokal");
        })
        .await
}
