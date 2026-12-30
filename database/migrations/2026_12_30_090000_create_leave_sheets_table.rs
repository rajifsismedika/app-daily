use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("leave_sheets", |table| {
            table.id();
            table.big_integer("employee_id").comment("Pemilik lembar isian");
            table
                .big_integer("leave_request_id")
                .nullable()
                .comment("Draf yang dibuat dari lembar ini; kosong sampai pertama kali disimpan");
            table.string("replacement_email").default("").comment("Tidak ada di form Excel");
            table.string("supervisor_email").default("").comment("Tidak ada di form Excel");
            table
                .integer("file_version")
                .default(1)
                .comment("Naik tiap file berubah setelah editor ditutup; bagian dari kunci dokumen");
            table.integer("revision").default(0).comment("Naik tiap hasil simpan diproses");
            table.text("error").nullable().comment("Alasan simpan terakhir ditolak, satu per baris");
            table.timestamps();

            table.index(["employee_id"]);
        })
        .await
}
