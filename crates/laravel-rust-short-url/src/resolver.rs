use std::sync::Arc;

use crate::{
    ShortUrl, ShortUrlError, ShortUrlStore, ShortUrlVisit, Timestamp, UserAgentDriver, VisitRequest,
};

/// Laravel equivalent of PHP's `Resolver::handleVisit`.
///
/// ```no_run
/// use laravel_rust_short_url::{ShortUrlResolver, VisitRequest};
///
/// async fn resolve_link() -> laravel::Result<String> {
///     let resolver = laravel::resolve::<ShortUrlResolver>().await?;
///     let (_, _, target) = resolver.handle_visit("release", &VisitRequest::default()).await?;
///     Ok(target)
/// }
/// ```
#[derive(Clone)]
pub struct ShortUrlResolver {
    store: ShortUrlStore,
    user_agent: Arc<dyn UserAgentDriver>,
}

impl ShortUrlResolver {
    /// Create a resolver with PHP's configurable user-agent driver.
    pub fn new(store: ShortUrlStore, user_agent: Arc<dyn UserAgentDriver>) -> Self {
        Self { store, user_agent }
    }

    /// Redeem a link like PHP's `Resolver::handleVisit`, using Laravel's clock.
    pub async fn handle_visit(
        &self,
        key: &str,
        request: &VisitRequest,
    ) -> Result<(ShortUrl, ShortUrlVisit, String), ShortUrlError> {
        self.store
            .record_visit_and_claim(key, request, self.user_agent.as_ref())
            .await
    }

    /// Redeem a link at an explicit time for deterministic access checks.
    pub async fn handle_visit_at(
        &self,
        key: &str,
        request: &VisitRequest,
        now: Timestamp,
    ) -> Result<(ShortUrl, ShortUrlVisit, String), ShortUrlError> {
        self.store
            .record_visit_and_claim_at(key, request, self.user_agent.as_ref(), now)
            .await
    }
}
