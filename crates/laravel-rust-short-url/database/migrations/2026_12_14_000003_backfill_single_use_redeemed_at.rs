use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "UPDATE short_urls \
         SET redeemed_at = ( \
             SELECT MIN(visited_at) FROM short_url_visits \
             WHERE short_url_visits.short_url_id = short_urls.id \
         ) \
         WHERE single_use = TRUE \
           AND redeemed_at IS NULL \
           AND EXISTS ( \
               SELECT 1 FROM short_url_visits \
               WHERE short_url_visits.short_url_id = short_urls.id \
           )",
    )
    .statement()
    .await?;
    Ok(())
}
