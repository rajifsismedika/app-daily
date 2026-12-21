use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("audit_events", |table| {
            table.id();
            table
                .big_integer("actor_employee_id")
                .comment("users.id pelaku aksi");
            table.string("action").comment("Aksi: create, update, delete, submit, verify, reject, backfill");
            table.string("target_type").comment("Tipe: note, evidence, plan_item, worklog_entry, support_capture");
            table.big_integer("target_id").comment("ID target");
            table.jsonb("before").nullable().comment("State sebelum aksi");
            table.jsonb("after").nullable().comment("State sesudah aksi");
            table.timestamps();

            table.index(["actor_employee_id", "created_at"]);
            table.index(["target_type", "target_id"]);
        })
        .await
}