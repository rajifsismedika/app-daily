use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("plan_items", |table| {
            table.id();
            table
                .date("week")
                .comment("Minggu rencana, selalu tanggal Senin");
            table
                .big_integer("employee_id")
                .comment("users.id pemilik rencana (PIC)");
            table.string("product_code").comment("Kode produk, bukan nama");
            table.string("title").comment("Judul pekerjaan tanpa nomor task");
            table
                .date("exec_date")
                .nullable()
                .comment("Rencana tanggal eksekusi");
            table
                .string("priority")
                .default("medium")
                .comment("high | medium | low");
            table
                .boolean("is_adhoc")
                .default(false)
                .comment("Pekerjaan adhoc di luar rencana awal");
            table
                .boolean("carry_over")
                .default(false)
                .comment("Dibawa dari minggu sebelumnya");
            table
                .date("first_planned")
                .comment("Tanggal pertama pekerjaan ini masuk rencana");
            table.text("blocker").nullable().comment("Kendala / issue");
            table
                .string("status")
                .default("not_started")
                .comment("not_started | in_progress | blocked | done | declined");
            table
                .date("done_date")
                .nullable()
                .comment("Tanggal selesai (hanya diisi saat status done)");
            table
                .string("origin")
                .default("planned")
                .comment("planned | adhoc | support | unplanned_done");
            table
                .big_integer("created_by_employee_id")
                .comment("users.id yang membuat baris ini");
            table
                .timestamp("backfilled_at")
                .nullable()
                .comment("Kapan baris ini diisi mundur");
            table
                .big_integer("backfilled_by_employee_id")
                .nullable()
                .comment("users.id yang mengisi mundur");
            table.timestamps();

            table.index(["week", "employee_id"]);
            table.index("product_code");
        })
        .await
}
