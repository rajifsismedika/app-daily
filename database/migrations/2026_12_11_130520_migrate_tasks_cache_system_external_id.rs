use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Add system and external_id columns
    tx.schema()
        .alter("tasks_cache", |table| {
            table.string("system").default("taskmgr").comment("External system (taskmgr)");
            table.string("external_id").comment("Task ID in external system");
        })
        .await?;

    // Copy data from taskmgr_task_id to external_id
    tx.query("UPDATE tasks_cache SET external_id = taskmgr_task_id WHERE external_id IS NULL")
        .update()
        .await?;

    // Add unique constraint on (system, external_id)
    tx.schema()
        .alter("tasks_cache", |table| {
            table.unique(["system", "external_id"]);
        })
        .await?;

    // Drop the old taskmgr_task_id column
    tx.schema()
        .alter("tasks_cache", |table| {
            table.drop_column("taskmgr_task_id");
        })
        .await
}