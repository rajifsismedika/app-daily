use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("task_status_events", |table| {
            table.id();
            table.string("system").comment("External system (taskmgr)");
            table.string("external_id").comment("Task ID in external system");
            table.string("from_status").nullable().comment("Mirrored status before the change");
            table.string("to_status").comment("Status after the change");
            table
                .string("holder_user_id")
                .nullable()
                .comment("TaskMgr user ID holding the task after the change; rework rate is counted per DEV_DONE holder");
            table
                .timestamp("detected_at")
                .comment("When this app noticed the change; never the exact TaskMgr time");
            table.timestamps();

            table.index(["system", "external_id", "detected_at"]);
        })
        .await
}
