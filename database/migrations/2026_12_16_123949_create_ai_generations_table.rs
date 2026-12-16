use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ai_generations", |table| {
            table.id();
            table
                .big_integer("user_id")
                .comment("User who initiated the AI generation");
            table
                .text("text")
                .comment("Original natural language text input");
            table
                .jsonb("product_codes")
                .comment("Product codes filter used for generation (empty = all)");
            table
                .string("status")
                .default("queued")
                .comment("queued | running | done | failed");
            table
                .jsonb("proposals")
                .nullable()
                .comment("Generated task proposals (when status=done)");
            table.text("error").nullable().comment("Error message when status=failed");
            table.timestamps();

            table.index("user_id");
            table.index("status");
            table.index(["user_id", "status"]);
        })
        .await
}
