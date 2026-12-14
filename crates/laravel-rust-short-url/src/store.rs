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
            let attributes = builder.to_attributes(now)?;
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

    /// Apply PHP's resolver access rules and atomically record the visit.
    ///
    /// A single-use claim and its visit row commit together. Visit listeners run after the
    /// outermost transaction commits. The returned string is the validated redirect target.
    pub async fn record_visit_and_claim(
        &self,
        key: &str,
        request: &VisitRequest,
        ua_driver: &dyn UserAgentDriver,
        now: Timestamp,
    ) -> Result<(ShortUrl, ShortUrlVisit, String), ShortUrlError> {
        let connection = self.connection().map_err(store_error)?;
        connection
            .transaction_with_attempts(3, async |tx| {
                let link_query = links(&connection).filter(col("url_key").eq(key));
                // The first write acquires SQLite's writer lock without a read-to-write upgrade.
                // It also creates a row version in PostgreSQL so a stale repeatable-read transaction
                // must retry. The stored timestamp stays unchanged.
                link_query
                    .update(values! { "updated_at": col("updated_at") })
                    .await?;

                let UrlRow(short_url) = link_query
                    .lock_for_update()
                    .first::<UrlRow>()
                    .await?
                    .ok_or(ShortUrlError::NotFound)?;
                let target = if short_url.forward_query_params {
                    forward_query_params(&short_url.destination_url, request.query_string.as_deref())?
                } else {
                    validate_redirect_destination(&short_url.destination_url)?
                };
                validate_redirect_status_code(i32::from(short_url.redirect_status_code))?;
                let redeemed = short_url.single_use
                    && visits(&connection)
                        .filter(col("short_url_id").eq(short_url.id))
                        .select(["id"])
                        .lock_for_update()
                        .first::<i64>()
                        .await?
                        .is_some();
                check_access(&short_url, u64::from(redeemed), now)?;

                let attributes = build_visit(&short_url, request, ua_driver, now);
                let id = visits(&connection)
                    .insert_get_id(visit_values(&attributes)?, "id")
                    .await?;
                let VisitRow(short_url_visit) = visits(&connection)
                    .filter(col("id").eq(id))
                    .first::<VisitRow>()
                    .await?
                    .ok_or_else(|| laravel::Error::msg("Inserted short URL visit is missing"))?;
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
                Ok((short_url, short_url_visit, target))
            })
            .await
            .map_err(store_error)
    }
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
