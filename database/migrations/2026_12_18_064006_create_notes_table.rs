use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notes", |table| {
            table.id();
            table
                .big_integer("employee_id")
                .comment("users.id pemilik catatan");
            table
                .string("kind")
                .comment("Jenis: training, documentation, sharing, code_review, process_improvement");
            table.string("title").comment("Judul catatan");
            table.text("detail").comment("Isi catatan detail");
            table.date("occurred_at").comment("Tanggal kejadian");
            table
                .string("status")
                .default("draft")
                .comment("Status: draft, submitted, verified, rejected");
            table
                .big_integer("reviewed_by_employee_id")
                .nullable()
                .comment("users.id yang review (Lead)");
            table.timestamp("reviewed_at").nullable().comment("Kapan direview");
            table.text("reject_reason").nullable().comment("Alasan ditolak");
            table.timestamp("backfilled_at").nullable().comment("Kapan di-backfill (tanggal lampau)");
            table
                .big_integer("backfilled_by_employee_id")
                .nullable()
                .comment("users.id yang backfill");
            table.timestamps();

            table.index(["employee_id", "occurred_at"]);
            table.index("status");
            table.index("kind");
        })
        .await
}