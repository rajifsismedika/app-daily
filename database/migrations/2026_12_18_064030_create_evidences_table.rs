use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("evidences", |table| {
            table.id();
            table
                .big_integer("note_id")
                .comment("notes.id");
            table
                .string("kind")
                .comment("Jenis: file, link");
            table.text("path_or_url").comment("Path file lokal atau URL");
            table.string("label").nullable().comment("Label deskriptif");
            table
                .big_integer("uploaded_by_employee_id")
                .comment("users.id yang upload");
            table.timestamps();

            table.index("note_id");
            table.index("kind");
        })
        .await
}