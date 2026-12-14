use laravel::db::{Driver, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let needs_index = !matches!(tx.driver(), Driver::MySql | Driver::MariaDb);
    tx.schema()
        .create("short_url_visits", |table| {
            table.id();
            table.foreign_id("short_url_id").references("short_urls").cascade_on_delete();
            if needs_index {
                table.index("short_url_id");
            }
            for field in [
                "ip_address",
                "operating_system",
                "operating_system_version",
                "browser",
                "browser_version",
                "device_type",
            ] {
                table.string(field).nullable();
            }
            table.text("referer_url").nullable();
            table.timestamp("visited_at").precision(6);
            table.timestamps().precision(6);
        })
        .await
}
