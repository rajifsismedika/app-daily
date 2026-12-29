use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("task_estimates", |table| {
            table.id();
            table.string("system").comment("External system (taskmgr)");
            table.string("external_id").comment("Task ID in external system");
            table
                .big_integer("developer_id")
                .comment("users.id pemilik estimasi developer; 0 = estimasi Lead");
            table
                .decimal("initial_hours", 5, 2)
                .comment("Nilai pertama; tidak pernah diubah");
            table.decimal("hours", 5, 2).comment("Nilai yang berlaku");
            table
                .decimal("ai_suggested_hours", 5, 2)
                .nullable()
                .comment("Saran AI Task Builder, bila berasal dari sana");
            table.timestamps();

            table.unique(["system", "external_id", "developer_id"]);
        })
        .await?;

    tx.schema()
        .create("task_estimate_revisions", |table| {
            table.id();
            table.foreign_id("task_estimate_id").constrained();
            table.decimal("old_hours", 5, 2).nullable();
            table.decimal("new_hours", 5, 2);
            table.text("reason").nullable().comment("Wajib untuk setiap revisi");
            table.big_integer("changed_by_employee_id").comment("users.id");
            table.timestamps();

            table.index(["task_estimate_id"]);
        })
        .await
}
