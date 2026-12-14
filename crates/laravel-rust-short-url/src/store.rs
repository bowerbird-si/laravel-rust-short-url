use laravel::db::{self, Builder, Connection, col, values};
use laravel_rust_short_url_core::{
    models::{build_visit, check_access},
    url::{forward_query_params, validate_redirect_destination, validate_redirect_status_code},
};

use crate::records::{UrlRow, VisitRow, now, url_values, visit_values};
use crate::{
    ShortUrl, ShortUrlBuilder, ShortUrlConfig, ShortUrlError, ShortUrlVisit, ShortUrlVisited, Timestamp,
    UserAgentDriver, VisitRequest,
};

const LINKS: &str = "short_urls";
const VISITS: &str = "short_url_visits";

/// Database operations for PHP's `ShortURL` and `ShortURLVisit` models.
///
/// ```
/// use laravel_rust_short_url::{ShortUrlConfig, ShortUrlStore};
///
/// let store = ShortUrlStore::new(&ShortUrlConfig::default());
/// ```
#[derive(Clone, Debug)]
pub struct ShortUrlStore {
    connection: Option<String>,
    max_key_generation_attempts: usize,
}

impl ShortUrlStore {
    /// Select storage as PHP's `short-url.connection` does.
    ///
    /// Call the asynchronous methods within a Laravel application scope.
    pub fn new(config: &ShortUrlConfig) -> Self {
        Self {
            connection: config.connection.clone().filter(|name| !name.is_empty()),
            max_key_generation_attempts: config.max_key_generation_attempts,
        }
    }

    fn connection(&self) -> laravel::Result<Connection> {
        match &self.connection {
            Some(name) => db::connection(name),
            None => db::default_connection(),
        }
    }

    /// Persist attributes as PHP's `Builder::make` does.
    ///
    /// Automatic keys retry collisions. Explicit keys and seeded keys report a duplicate.
    pub async fn create(&self, builder: ShortUrlBuilder) -> Result<ShortUrl, ShortUrlError> {
        let now = now().map_err(store_error)?;
        let connection = self.connection().map_err(store_error)?;
        let fixed = builder.has_fixed_key();
        let attempts = if fixed {
            1
        } else {
            self.max_key_generation_attempts
        };

        for _ in 0..attempts {
            let attributes = builder.build_for_create(now)?;
            if links(&connection)
                .filter(col("url_key").eq(&attributes.url_key))
                .exists()
                .await
                .map_err(store_error)?
            {
                if fixed {
                    return Err(ShortUrlError::DuplicateUrlKey {
                        key: attributes.url_key,
                    });
                }
                continue;
            }

            let values = url_values(&attributes, now).map_err(store_error)?;
            let inserted = connection
                .transaction(async |_| {
                    let id = links(&connection).insert_get_id(values, "id").await?;
                    links(&connection)
                        .filter(col("id").eq(id))
                        .first::<UrlRow>()
                        .await?
                        .ok_or_else(|| laravel::Error::msg("Inserted short URL is missing"))
                })
                .await;
            match inserted {
                Ok(row) => return Ok(row.0),
                Err(error) if db::is_unique_violation(&error) => {
                    if fixed {
                        return Err(ShortUrlError::DuplicateUrlKey {
                            key: attributes.url_key,
                        });
                    }
                }
                Err(error) => return Err(store_error(error)),
            }
        }
        Err(ShortUrlError::KeyGenerationExhausted { attempts })
    }

    /// Look up the stored, encoded key as in PHP's `ShortURL::findByKey`.
    pub async fn find_by_key(&self, key: &str) -> Result<Option<ShortUrl>, ShortUrlError> {
        let connection = self.connection().map_err(store_error)?;
        links(&connection)
            .filter(col("url_key").eq(key))
            .first::<UrlRow>()
            .await
            .map(|row| row.map(|row| row.0))
            .map_err(store_error)
    }

    /// Find all links to the stored destination as in PHP's `ShortURL::findByDestinationURL`.
    pub async fn find_by_destination_url(
        &self,
        destination_url: &str,
    ) -> Result<Vec<ShortUrl>, ShortUrlError> {
        let connection = self.connection().map_err(store_error)?;
        links(&connection)
            .filter(col("destination_url").eq(destination_url))
            .order_by(col("id").asc())
            .get::<UrlRow>()
            .await
            .map(|rows| rows.into_iter().map(|row| row.0).collect())
            .map_err(store_error)
    }

    /// Load a link's visit history as in PHP's `ShortURL::visits`.
    pub async fn visits_for(&self, short_url_id: i64) -> Result<Vec<ShortUrlVisit>, ShortUrlError> {
        let connection = self.connection().map_err(store_error)?;
        visits(&connection)
            .filter(col("short_url_id").eq(short_url_id))
            .order_by(col("id").asc())
            .get::<VisitRow>()
            .await
            .map(|rows| rows.into_iter().map(|row| row.0).collect())
            .map_err(store_error)
    }

    /// Find the parent link as in PHP's `ShortURLVisit::shortURL`.
    pub async fn short_url_for_visit(
        &self,
        visit: &ShortUrlVisit,
    ) -> Result<Option<ShortUrl>, ShortUrlError> {
        let connection = self.connection().map_err(store_error)?;
        links(&connection)
            .filter(col("id").eq(visit.short_url_id))
            .first::<UrlRow>()
            .await
            .map(|row| row.map(|row| row.0))
            .map_err(store_error)
    }

    /// Backfill `redeemed_at` for imported or legacy single-use links that already have visit rows.
    ///
    /// Call this after importing pre-existing rows (or let the bundled migrations run it) before
    /// pruning `short_url_visits`, so redeemed single-use links remain exhausted.
    pub async fn backfill_redeemed_at(&self) -> Result<u64, ShortUrlError> {
        let connection = self.connection().map_err(store_error)?;
        connection
            .query(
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
            .update()
            .await
            .map_err(store_error)
    }

    /// Apply PHP's resolver access rules and atomically record the visit.
    ///
    /// The clock is sampled inside each attempt, after locking a single-use link. The
    /// claim and visit row commit together, and listeners run after the outermost commit.
    /// The returned string is the validated redirect target.
    pub async fn record_visit_and_claim(
        &self,
        key: &str,
        request: &VisitRequest,
        ua_driver: &dyn UserAgentDriver,
    ) -> Result<(ShortUrl, ShortUrlVisit, String), ShortUrlError> {
        self.record_visit_with_clock(key, request, ua_driver, now).await
    }

    /// Apply PHP's resolver access rules at a fixed time, including on transaction retries.
    pub async fn record_visit_and_claim_at(
        &self,
        key: &str,
        request: &VisitRequest,
        ua_driver: &dyn UserAgentDriver,
        fixed_now: Timestamp,
    ) -> Result<(ShortUrl, ShortUrlVisit, String), ShortUrlError> {
        self.record_visit_with_clock(key, request, ua_driver, || Ok(fixed_now))
            .await
    }

    async fn record_visit_with_clock(
        &self,
        key: &str,
        request: &VisitRequest,
        ua_driver: &dyn UserAgentDriver,
        clock: impl Fn() -> laravel::Result<Timestamp>,
    ) -> Result<(ShortUrl, ShortUrlVisit, String), ShortUrlError> {
        let connection = self.connection().map_err(store_error)?;
        let link_query = links(&connection).filter(col("url_key").eq(key));
        // Read the mode before starting the transaction so a single-use attempt can
        // take SQLite's writer lock without first creating a deferred read snapshot.
        let single_use = link_query
            .clone()
            .select(["single_use"])
            .first::<bool>()
            .await
            .map_err(store_error)?
            .ok_or(ShortUrlError::NotFound)?;
        let clock = &clock;
        connection
            .transaction_with_attempts(3, async |tx| {
                let UrlRow(mut short_url) = if single_use {
                    lock_link(&link_query).await?
                } else {
                    let row = link_query
                        .first::<UrlRow>()
                        .await?
                        .ok_or(ShortUrlError::NotFound)?;
                    if row.0.single_use {
                        // The stored mode changed after the preliminary read.
                        lock_link(&link_query).await?
                    } else {
                        row
                    }
                };
                let now = clock()?;
                let target = if short_url.forward_query_params {
                    forward_query_params(&short_url.destination_url, request.query_string.as_deref())?
                } else {
                    validate_redirect_destination(&short_url.destination_url)?
                };
                validate_redirect_status_code(i32::from(short_url.redirect_status_code))?;
                let legacy_visit_at = if short_url.single_use && short_url.redeemed_at.is_none() {
                    visits(&connection)
                        .filter(col("short_url_id").eq(short_url.id))
                        .order_by(col("visited_at").asc())
                        .select(["visited_at"])
                        .lock_for_update()
                        .first::<Timestamp>()
                        .await?
                } else {
                    None
                };
                if let Some(visited_at) = legacy_visit_at {
                    // Heal legacy single-use rows that have existing visit history before returning.
                    links(&connection)
                        .filter(col("id").eq(short_url.id))
                        .filter(col("redeemed_at").is_null())
                        .update(values! { "redeemed_at": visited_at })
                        .await?;
                    return Ok(Err(ShortUrlError::SingleUseExhausted));
                }
                check_access(&short_url, 0, now)?;
                if short_url.single_use {
                    let claimed = links(&connection)
                        .filter(col("id").eq(short_url.id))
                        .filter(col("redeemed_at").is_null())
                        .update(values! { "redeemed_at": now })
                        .await?;
                    if claimed != 1 {
                        return Err(ShortUrlError::SingleUseExhausted.into());
                    }
                }

                let attributes = build_visit(&short_url, request, ua_driver, now);
                let id = visits(&connection)
                    .insert_get_id(visit_values(&attributes)?, "id")
                    .await?;
                let VisitRow(short_url_visit) = visits(&connection)
                    .filter(col("id").eq(id))
                    .first::<VisitRow>()
                    .await?
                    .ok_or_else(|| laravel::Error::msg("Inserted short URL visit is missing"))?;
                if short_url.single_use {
                    short_url.redeemed_at = Some(short_url_visit.visited_at);
                }
                let event = ShortUrlVisited {
                    short_url: short_url.clone(),
                    short_url_visit: short_url_visit.clone(),
                };
                tx.after_commit(move || async {
                    if let Err(error) = laravel::event::dispatch(event).await {
                        laravel::report(error);
                    }
                    Ok(())
                })
                .await?;
                Ok(Ok((short_url, short_url_visit, target)))
            })
            .await
            .map_err(store_error)?
    }
}

async fn lock_link(link: &Builder) -> laravel::Result<UrlRow> {
    // A write first takes SQLite's writer lock. In PostgreSQL it also orders concurrent
    // writers under repeatable read. MySQL may report zero changed rows for the no-op.
    link.clone()
        .filter(col("single_use").eq(true))
        .filter(col("redeemed_at").is_null())
        .update(values! { "updated_at": col("updated_at") })
        .await?;
    link.clone()
        .lock_for_update()
        .first::<UrlRow>()
        .await?
        .ok_or_else(|| ShortUrlError::NotFound.into())
}

fn links(connection: &Connection) -> Builder {
    connection.table(LINKS).use_write_connection()
}

fn visits(connection: &Connection) -> Builder {
    connection.table(VISITS).use_write_connection()
}

pub(crate) fn store_error(error: laravel::Error) -> ShortUrlError {
    error
        .downcast_ref::<ShortUrlError>()
        .cloned()
        .unwrap_or_else(|| ShortUrlError::Store {
            message: error.to_string(),
        })
}
