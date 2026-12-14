use laravel::db::{Driver, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let collation = match tx.driver() {
        Driver::MySql => Some("utf8mb4_0900_bin"),
        Driver::MariaDb => Some("utf8mb4_nopad_bin"),
        _ => None,
    };
    tx.schema()
        .create("short_urls", |table| {
            if collation.is_some() {
                table.charset("utf8mb4");
            }
            table.id();
            table.text("destination_url");
            let key = table.string("url_key").length(255).unique();
            if let Some(collation) = collation {
                key.collation(collation);
            }
            table.text("default_short_url");
            table.boolean("single_use").default(false);
            table.boolean("forward_query_params").default(false);
            table.boolean("track_visits").default(true);
            table.integer("redirect_status_code").default(301);
            for flag in [
                "track_ip_address",
                "track_operating_system",
                "track_operating_system_version",
                "track_browser",
                "track_browser_version",
                "track_referer_url",
                "track_device_type",
            ] {
                table.boolean(flag).default(false);
            }
            table.timestamp("activated_at").precision(6).nullable();
            table.timestamp("deactivated_at").precision(6).nullable();
            table.timestamp("redeemed_at").precision(6).nullable();
            table.timestamps().precision(6);
        })
        .await
}
