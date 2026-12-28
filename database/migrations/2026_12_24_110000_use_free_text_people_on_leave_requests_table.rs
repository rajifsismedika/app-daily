use laravel::db::Transaction;

/// Supervisor and replacement are typed names + emails (auto-filled in the UI), not `users` rows.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("leave_requests", |table| {
            table.drop_column(["supervisor_id", "replacement_id"]);
            table.string("supervisor_name").default("").comment("Nama atasan (terisi otomatis, bisa diubah)");
            table.string("supervisor_email").default("").comment("Email atasan");
            table.string("replacement_name").default("").comment("Nama karyawan pengganti");
            table.string("replacement_email").default("").comment("Email pengganti (penanda tangan Documenso)");
        })
        .await
}
