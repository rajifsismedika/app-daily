use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tasks_cache", |table| {
            table.id();
            table.string("taskmgr_task_id").unique().comment("ID task dari TaskMgr (string UUID)");
            table.string("product_code").comment("Kode produk referensi TaskMgr");
            table.string("module_code").nullable().comment("Kode modul task");
            table.string("title").comment("Judul task");
            table.string("type_code").nullable().comment("Kode tipe task");
            table.string("severity_code").nullable().comment("Kode severity");
            table.string("status").comment("Status task");
            table.string("pre_assigned_user_id").nullable().comment("ID pre-assigned user dari TaskMgr");
            table.string("taken_by_user_id").nullable().comment("ID user yang mengambil task");
            table.timestamp("dev_done_at").nullable().comment("Tanggal dev selesai");
            table.timestamp("qc_done_at").nullable().comment("Tanggal QC selesai");
            table.timestamp("synced_at").nullable().comment("Timestamp sinkronisasi cache");
            table.timestamps();

            table.index("product_code");
            table.index("status");
        })
        .await
}