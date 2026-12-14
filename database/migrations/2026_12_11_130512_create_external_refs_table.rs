use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("external_refs", |table| {
            table.id();
            table.string("entity_type").comment("Type of local entity (plan_item | worklog_entry | task_cache | support_capture | note)");
            table.big_integer("entity_id").comment("Local entity ID");
            table.string("system").comment("External system (taskmgr | odoo | ...)");
            table.string("external_id").comment("ID in the external system");
            table.string("external_url").nullable().comment("URL to the external object");
            table.timestamp("synced_at").nullable().comment("When this reference was last synced");
            table.jsonb("meta").nullable().comment("Additional metadata");
            table.timestamps();

            table.unique(["system", "entity_type", "entity_id"]);
            table.index(["system", "external_id"]);
        })
        .await
}