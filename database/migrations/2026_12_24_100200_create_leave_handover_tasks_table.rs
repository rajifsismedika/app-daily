use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("leave_handover_tasks", |table| {
            table.id();
            table.big_integer("leave_request_id").comment("leave_requests.id");
            table.integer("position").comment("Urutan baris Form PTK");
            table.text("description").comment("Uraian tugas yang didelegasikan");
            table.date("due_date").comment("Tenggat");
            table.timestamps();

            table.index(["leave_request_id", "position"]);
        })
        .await
}
