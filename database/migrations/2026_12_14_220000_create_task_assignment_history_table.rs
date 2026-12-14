use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("task_assignment_history", |table| {
            table.id();
            table
                .string("system")
                .comment("External system (taskmgr)");
            table
                .string("external_id")
                .comment("Task ID in external system");
            table
                .big_integer("task_cache_id")
                .comment("Local tasks_cache.id (nullable if task not yet mirrored)");
            table
                .string("actor_user_id")
                .comment("TaskMgr user ID who performed the action");
            table
                .string("action")
                .comment("Action type: taken, dev_done, reassigned, released, hold, unhold");
            table
                .string("previous_assignee_id")
                .nullable()
                .comment("Previous assignee TaskMgr user ID (for reassign/takeover)");
            table
                .string("new_assignee_id")
                .nullable()
                .comment("New assignee TaskMgr user ID");
            table
                .jsonb("meta")
                .nullable()
                .comment("Extra context: reason, hold_category, etc.");
            table.timestamp("occurred_at").comment("When the action happened in TaskMgr");
            table.timestamps();

            table.index(["system", "external_id", "occurred_at"]);
            table.index(["task_cache_id", "occurred_at"]);
            table.index(["actor_user_id", "occurred_at"]);
        })
        .await
}