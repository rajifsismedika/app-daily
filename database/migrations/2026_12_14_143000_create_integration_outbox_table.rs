use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("integration_outbox", |table| {
            table.id();
            table.string("system").comment("External system (taskmgr | odoo | ...)");
            table.string("event_type").comment("Event type: task.taken, task.dev_done, worklog.sent, plan.changed, note.verified, task.created");
            table.string("entity_type").comment("Local entity type: task_cache, worklog_entry, plan_item, support_capture, note");
            table.big_integer("entity_id").comment("Local entity ID");
            table.jsonb("payload").comment("Event payload for the outbox consumer");
            table
                .string("status")
                .default("pending")
                .comment("pending | sending | sent | failed | needs_check");
            table
                .integer("attempts")
                .default(0)
                .comment("Number of delivery attempts");
            table.text("last_error").nullable().comment("Last error message if failed");
            table.timestamp("next_attempt_at").nullable().comment("When to retry next");
            table.timestamp("sent_at").nullable().comment("When successfully sent");
            table.timestamps();

            table.index(["system", "event_type"]);
            table.index(["entity_type", "entity_id"]);
            table.index(["status", "next_attempt_at"]);
        })
        .await
}