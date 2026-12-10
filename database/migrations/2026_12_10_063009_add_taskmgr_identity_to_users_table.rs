use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("taskmgr_username").nullable().unique();
            table.string("taskmgr_user_id").nullable();
            table.string("level").default("senior");
            table.date("joined_at").nullable();
            table.date("left_at").nullable();
        })
        .await
}
