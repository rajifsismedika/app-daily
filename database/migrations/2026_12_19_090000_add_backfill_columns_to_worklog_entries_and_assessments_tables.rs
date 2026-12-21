use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("worklog_entries", |table| {
            table
                .timestamp("backfilled_at")
                .nullable()
                .comment("Kapan di-backfill (tanggal lampau)");
            table
                .big_integer("backfilled_by_employee_id")
                .nullable()
                .comment("users.id yang backfill");
        })
        .await?;

    tx.schema()
        .alter("assessments", |table| {
            table
                .timestamp("backfilled_at")
                .nullable()
                .comment("Kapan di-backfill (periode lampau)");
            table
                .big_integer("backfilled_by_employee_id")
                .nullable()
                .comment("users.id yang backfill");
        })
        .await
}
