use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("assessments", |table| {
            table.id();
            table
                .big_integer("employee_id")
                .comment("users.id karyawan yang dinilai");
            table
                .string("period")
                .comment("Periode penilaian YYYY-MM");
            table
                .string("dimension")
                .comment("Dimensi: team_communication / stakeholder");
            table
                .big_integer("positive_feedback")
                .unsigned()
                .default(0)
                .comment("Jumlah feedback positif");
            table
                .big_integer("total_feedback")
                .unsigned()
                .default(0)
                .comment("Total feedback");
            table.text("note").nullable().comment("Catatan tambahan");
            table
                .string("source")
                .nullable()
                .comment("Sumber: manual / ai");
            table.timestamps();

            table.unique(&["employee_id", "period", "dimension"]);
            table.index("period");
            table.index("dimension");
        })
        .await
}