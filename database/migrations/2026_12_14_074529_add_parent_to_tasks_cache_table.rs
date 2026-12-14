use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tasks_cache", |table| {
            table
                .string("parent_external_id")
                .nullable()
                .comment("ID task induk dari TaskMgr; null untuk task root");
            table
                .boolean("is_subtask")
                .default(false)
                .comment("Flag sub-task dari TaskMgr");

            table.index("parent_external_id");
        })
        .await
}
