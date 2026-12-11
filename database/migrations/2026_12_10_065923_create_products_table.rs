use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("products", |table| {
            table.id();
            table.string("product_code").unique().comment("Kode produk dari TaskMgr master/products");
            table.string("name").comment("Nama produk");
            table.string("category").nullable().comment("Kategori produk");
            table.boolean("is_synced").default(false).comment("Diaktifkan Lead; true = ikut sinkronisasi task");
            table.timestamp("last_synced_at").nullable().comment("Timestamp sinkronisasi terakhir berhasil");
            table.timestamps();
        })
        .await
}