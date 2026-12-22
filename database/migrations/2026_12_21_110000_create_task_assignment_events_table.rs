use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("task_assignment_events", |table| {
            table.id();
            table.string("system").comment("External system (taskmgr)");
            table.string("external_id").comment("Task ID in external system");
            table
                .string("field")
                .comment("Changed field: taken_by, pre_assigned");
            table
                .string("from_user_id")
                .nullable()
                .comment("TaskMgr user ID before the change");
            table
                .string("to_user_id")
                .nullable()
                .comment("TaskMgr user ID after the change");
            table
                .string("source")
                .default("CHANGE_DETECTION")
                .comment("CHANGE_DETECTION or APP_ACTION; detected_at is never the exact TaskMgr time");
            table
                .timestamp("detected_at")
                .comment("When this app noticed the change");
            table
                .string("actor_user_id")
                .nullable()
                .comment("TaskMgr user ID of our own action that caused the change");
            table
                .big_integer("outbox_id")
                .nullable()
                .comment("integration_outbox.id when the change came from our own action");
            table.timestamps();

            table.index(["system", "external_id", "detected_at"]);
        })
        .await
}
