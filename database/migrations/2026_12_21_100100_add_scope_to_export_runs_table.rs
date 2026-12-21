use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("export_runs", |table| {
            table
                .string("scope")
                .nullable()
                .comment("team / all: cakupan karyawan saat ekspor dibuat");
        })
        .await
}
