use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("team_members", |table| {
            table.id();
            table.big_integer("lead_id").comment("users.id Lead yang memantau");
            table.big_integer("employee_id").comment("users.id anggota yang dipantau");
            table.timestamps();

            table.unique(["lead_id", "employee_id"]);
            table.index(["lead_id"]);
        })
        .await
}
