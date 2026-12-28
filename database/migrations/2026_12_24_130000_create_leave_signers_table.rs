use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("leave_signers", |table| {
            table.id();
            table.big_integer("leave_request_id").comment("leave_requests.id");
            table.string("role").comment("pemohon, pengganti, atasan");
            table.string("name").comment("Nama penanda tangan");
            table.string("email").comment("Email penanda tangan");
            table.integer("signing_order").comment("Urutan tanda tangan (1 = pertama)");
            table
                .string("external_id")
                .nullable()
                .comment("Id recipient di sistem tanda tangan (Documenso)");
            table
                .text("signing_url")
                .nullable()
                .comment("Tautan tanda tangan; rahasia, hanya tampil ke pemiliknya");
            table
                .string("status")
                .default("pending")
                .comment("pending, signed, declined");
            table.timestamp("signed_at").nullable().comment("Kapan menandatangani");
            table.timestamps();

            table.unique(["leave_request_id", "role"]);
        })
        .await
}
