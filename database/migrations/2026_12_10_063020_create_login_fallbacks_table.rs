use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("login_fallbacks", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("password_hash");
            table.timestamp("last_verified_at").nullable();
            table.timestamps();

            table.unique(["user_id"]);
        })
        .await
}
