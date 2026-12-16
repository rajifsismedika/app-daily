use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("ai_generations", |table| {
            table
                .jsonb("approved_proposals")
                .nullable()
                .comment("Approved task proposals with edited values from user");
            table
                .string("approval_status")
                .nullable()
                .default("pending_approval")
                .comment("pending_approval | approved | partial | approval_failed");
        })
        .await
}
