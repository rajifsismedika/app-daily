use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("worklog_entries", |table| {
            table.id();
            table
                .big_integer("employee_id")
                .comment("users.id pemilik worklog");
            table
                .date("work_date")
                .comment("Tanggal pekerjaan");
            table
                .decimal("hours", 4, 2)
                .comment("Jam kerja");
            table
                .text("description")
                .comment("Uraian pekerjaan");
            table
                .string("idempotency_key")
                .unique()
                .comment("hash(employee, task, tanggal, jam, deskripsi ternormalisasi)");
            table
                .string("status")
                .default("queued")
                .comment("queued | sending | sent | needs_check | already_exists | cancelled");
            table
                .integer("attempts")
                .default(0)
                .comment("Jumlah percobaan kirim");
            table.text("last_error").nullable().comment("Pesan error / alasan perlu dicek");
            table
                .timestamp("sent_at")
                .nullable()
                .comment("Kapan TaskMgr menerima worklog");
            table
                .big_integer("resolved_by_employee_id")
                .nullable()
                .comment("users.id yang menyelesaikan status needs_check/already_exists");
            table
                .timestamp("resolved_at")
                .nullable()
                .comment("Kapan status diselesaikan manual");
            table.timestamps();

            table.index(["employee_id", "work_date"]);
            table.index("status");
        })
        .await
}