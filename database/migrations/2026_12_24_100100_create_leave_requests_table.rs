use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("leave_requests", |table| {
            table.id();
            table.big_integer("employee_id").comment("users.id pemohon");
            table
                .big_integer("supervisor_id")
                .nullable()
                .comment("users.id atasan (Lead dari team_members), otomatis");
            table.big_integer("replacement_id").comment("users.id pengganti");
            table
                .string("leave_type")
                .comment("annual, maternity, marriage, sick, other");
            table
                .string("leave_type_other")
                .nullable()
                .comment("Isian jenis cuti bila leave_type = other");
            table.date("start_date").comment("Mulai cuti");
            table.date("end_date").comment("Selesai cuti");
            table.integer("total_days").comment("Jumlah hari kerja (Sen-Jum), dihitung server");
            table.date("return_date").comment("Masuk kembali");
            table.text("notes").comment("Keperluan / alasan");
            table.text("destination").comment("Alamat selama cuti");
            table.string("leave_phone").comment("Telepon selama cuti");
            table
                .string("status")
                .default("draft")
                .comment("draft, sending, pending_signature, completed, declined, cancelled, failed");
            table.jsonb("profile_snapshot").nullable().comment("Salinan profil saat kirim");
            table.string("document_path").nullable().comment("PDF terbaru");
            table.string("signed_document_path").nullable().comment("PDF bertanda tangan");
            table.timestamp("submitted_at").nullable().comment("Kapan dikirim");
            table.timestamp("completed_at").nullable().comment("Kapan selesai ditandatangani");
            table.text("last_error").nullable().comment("Error kirim terakhir");
            table.timestamps();

            table.index(["employee_id", "start_date"]);
            table.index("status");
        })
        .await
}
