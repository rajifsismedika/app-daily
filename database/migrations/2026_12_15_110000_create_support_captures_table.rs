use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("support_captures", |table| {
            table.id();
            table
                .big_integer("employee_id")
                .comment("users.id pencatat support");
            table.string("product_code").comment("Kode produk, bukan nama");
            table
                .string("module_code")
                .nullable()
                .comment("Kode modul; boleh kosong bila belum diketahui");
            table.text("problem").comment("Masalah / catatan bantuan yang ditulis developer");
            table
                .string("source")
                .comment("chat_group | pm | qa | client");
            table.decimal("hours", 4, 2).comment("Jam yang dipakai untuk bantuan ini");
            table.date("work_date").comment("Tanggal pekerjaan");
            table.text("reported_by").nullable().comment("Pelapor, teks bebas");
            table
                .string("correlation_id")
                .unique()
                .comment("Kunci idempoten; dipakai mencocokkan setelah task TaskMgr dibuat");
            table
                .big_integer("plan_item_id")
                .nullable()
                .comment("plan_items.id pasangan capture ini");
            table
                .string("status")
                .default("draft")
                .comment("draft | queued | published | failed");
            table
                .text("last_error")
                .nullable()
                .comment("Alasan gagal / alasan perlu dicek manusia");
            table
                .timestamp("published_at")
                .nullable()
                .comment("Kapan task TaskMgr tertaut dan worklog masuk antrean");
            table.timestamps();

            table.index(["employee_id", "work_date"]);
            table.index("status");
        })
        .await
}
