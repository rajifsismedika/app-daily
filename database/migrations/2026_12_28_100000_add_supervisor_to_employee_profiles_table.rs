use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("employee_profiles", |table| {
            table
                .string("supervisor_name")
                .default("")
                .comment("Nama atasan pilihan karyawan; kosong = ikut Lead tim");
            table
                .string("supervisor_email")
                .default("")
                .comment("Email atasan pilihan karyawan");
        })
        .await
}
