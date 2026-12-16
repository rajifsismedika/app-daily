use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ai_configs", |table| {
            table.id();
            table
                .big_integer("user_id")
                .comment("User who owns this AI configuration");
            table
                .text("base_url")
                .comment("Base URL of the AI API endpoint (e.g., https://api.openai.com/v1)");
            table
                .text("api_key_encrypted")
                .comment("Encrypted API key for the AI service");
            table
                .text("model")
                .comment("Model identifier (e.g., gpt-4o, claude-3-opus)");
            table
                .boolean("is_active")
                .default(true)
                .comment("Whether this configuration is active");
            table.timestamps();
            table.unique("user_id");
            table.index("user_id");
        })
        .await
}
