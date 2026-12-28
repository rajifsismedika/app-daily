use laravel::db::Transaction;

/// Fields the printed form needs that the first draft schema lacked.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("leave_requests", |table| {
            table
                .string("office_location")
                .default("head_office")
                .comment("Lokasi kerja: head_office (Kantor Pusat) / site");
            table
                .string("replacement_department_code")
                .default("")
                .comment("Departemen pengganti (Form PTK)");
            table
                .string("replacement_position_code")
                .default("")
                .comment("Jabatan pengganti (Form PTK)");
        })
        .await
}
