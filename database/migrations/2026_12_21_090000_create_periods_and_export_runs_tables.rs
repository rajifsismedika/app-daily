use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("periods", |table| {
            table.id();
            table.string("period").comment("Periode YYYY-MM");
            table
                .timestamp("locked_at")
                .nullable()
                .comment("Kapan periode dikunci; kosong = terbuka");
            table
                .big_integer("locked_by_employee_id")
                .nullable()
                .comment("users.id yang mengunci");
            table.timestamps();

            table.unique(["period"]);
        })
        .await?;

    tx.schema()
        .create("export_runs", |table| {
            table.id();
            table.string("kind").comment("weekly_plan / period");
            table.string("period").comment("Periode YYYY-MM atau Senin minggu");
            table.string("format").comment("tsv / csv / json");
            table.string("path").nullable().comment("Lokasi berkas bila disimpan");
            table
                .big_integer("created_by_employee_id")
                .comment("users.id yang mengekspor");
            table.timestamps();

            table.index(["kind", "period"]);
        })
        .await
}
