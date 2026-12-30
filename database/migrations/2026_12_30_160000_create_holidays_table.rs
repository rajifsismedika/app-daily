use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("holidays", |table| {
            table.id();
            table.date("date").comment("Tanggal merah, tidak dihitung sebagai hari kerja");
            table.string("name").comment("Keterangan, mis. Hari Raya Natal");
            table.timestamps();

            table.unique(["date"]);
        })
        .await
}
