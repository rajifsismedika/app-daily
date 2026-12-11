use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sync_runs", |table| {
            table.id();
            table.string("product_code").comment("Produk yang disinkronkan");
            table.string("status").comment("running | success | failed");
            table.integer("fetched_count").default(0).comment("Jumlah task diambil dari API");
            table.integer("upserted_count").default(0).comment("Jumlah task baru/diperbarui");
            table.text("error_message").nullable().comment("Pesan error jika gagal");
            table.timestamp("started_at").comment("Mulai sinkronisasi");
            table.timestamp("finished_at").nullable().comment("Selesai sinkronisasi");
            table.timestamps();

            table.index("product_code");
            table.index("status");
        })
        .await
}