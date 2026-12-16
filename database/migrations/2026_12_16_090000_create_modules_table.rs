use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("modules", |table| {
            table.id();
            table
                .string("code")
                .unique()
                .comment("Kode modul dari TaskMgr master/modules; unik global lintas produk");
            table.string("name").comment("Nama modul");
            table.string("product_code").comment("Kode produk induk dari master/products");
            table
                .string("parent_code")
                .nullable()
                .comment("Kode modul induk; NULL untuk modul root");
            table.integer("level").nullable().comment("Kedalaman modul pada hierarki TaskMgr");
            table.boolean("is_active").default(true).comment("Status aktif dari TaskMgr");
            table.timestamps();
            table.index("product_code");
        })
        .await
}
