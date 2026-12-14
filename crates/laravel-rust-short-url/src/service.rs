use std::sync::Arc;

use laravel_rust_short_url_core::config::normalize_prefix;

use crate::records::now;
use crate::store::store_error;
use crate::{
    NewShortUrl, ShortUrl, ShortUrlBuilder, ShortUrlConfig, ShortUrlError, ShortUrlStore, ShortUrlVisit,
    Timestamp, UrlKeyGenerator,
};

/// Laravel entry point for PHP's `ShortURL` facade and model queries.
///
/// ```no_run
/// use laravel_rust_short_url::{ShortUrl, ShortUrlService};
///
/// async fn create_link() -> laravel::Result<ShortUrl> {
///     let service = laravel::resolve::<ShortUrlService>().await?;
///     let link = service.builder()?.destination_url("https://example.com/guide").make().await?;
///     Ok(link)
/// }
/// ```
#[derive(Clone)]
pub struct ShortUrlService {
    store: ShortUrlStore,
    config: ShortUrlConfig,
    app_url: String,
    key_generator: Arc<dyn UrlKeyGenerator>,
}

impl ShortUrlService {
    /// Construct the equivalent of PHP's configured `ShortURL` facade.
    pub fn new(
        store: ShortUrlStore,
        config: ShortUrlConfig,
        app_url: impl Into<String>,
        key_generator: Arc<dyn UrlKeyGenerator>,
    ) -> Self {
        Self {
            store,
            config,
            app_url: app_url.into(),
            key_generator,
        }
    }

    /// Start a fluent builder as in PHP's `ShortURL::destinationUrl`.
    pub fn builder(&self) -> Result<ShortUrlMaker, ShortUrlError> {
        let builder = ShortUrlBuilder::new(self.config.clone(), &self.app_url)?
            .key_generator(Arc::clone(&self.key_generator));
        Ok(ShortUrlMaker {
            store: self.store.clone(),
            builder,
        })
    }

    /// Find a link by its stored key as in PHP's `ShortURL::findByKey`.
    pub async fn find_by_key(&self, key: &str) -> Result<Option<ShortUrl>, ShortUrlError> {
        self.store.find_by_key(key).await
    }

    /// Find links to a destination as in PHP's `ShortURL::findByDestinationURL`.
    pub async fn find_by_destination_url(
        &self,
        destination_url: &str,
    ) -> Result<Vec<ShortUrl>, ShortUrlError> {
        self.store.find_by_destination_url(destination_url).await
    }

    /// Find visit history as in PHP's `ShortURL::visits`.
    pub async fn visits(&self, link: &ShortUrl) -> Result<Vec<ShortUrlVisit>, ShortUrlError> {
        self.store.visits_for(link.id).await
    }

    /// Find the visit's parent as in PHP's `ShortURLVisit::shortURL`.
    pub async fn short_url(&self, visit: &ShortUrlVisit) -> Result<Option<ShortUrl>, ShortUrlError> {
        self.store.short_url_for_visit(visit).await
    }

    /// Backfill `redeemed_at` for legacy or imported single-use links that already have visit rows.
    pub async fn backfill_redeemed_at(&self) -> Result<u64, ShortUrlError> {
        self.store.backfill_redeemed_at().await
    }

    /// Read the configured route prefix as in PHP's `Builder::prefix`.
    pub fn prefix(&self) -> Option<String> {
        normalize_prefix(self.config.prefix.as_deref()).filter(|prefix| !prefix.is_empty())
    }

    /// Read the configured middleware labels as in PHP's `Builder::middleware`.
    pub fn middleware(&self) -> &[String] {
        &self.config.middleware
    }
}

/// A fluent equivalent of PHP's `Builder` with Laravel persistence.
///
/// ```no_run
/// use laravel_rust_short_url::{ShortUrl, ShortUrlService};
///
/// async fn create_one_time_link(service: &ShortUrlService) -> laravel::Result<ShortUrl> {
///     let link = service.builder()?
///         .destination_url("https://example.com/guide")
///         .single_use(true)
///         .make()
///         .await?;
///     Ok(link)
/// }
/// ```
pub struct ShortUrlMaker {
    store: ShortUrlStore,
    builder: ShortUrlBuilder,
}

macro_rules! options {
    ($(#[doc = $doc:literal] fn $name:ident($input:ident: $type:ty);)*) => {
        $(
            #[doc = $doc]
            pub fn $name(mut self, $input: $type) -> Self {
                self.builder = self.builder.$name($input);
                self
            }
        )*
    };
}

impl ShortUrlMaker {
    options! {
        /// Set the target as in PHP's `Builder::destinationUrl`.
        fn destination_url(url: impl Into<String>);
        /// Set a custom key as in PHP's `Builder::urlKey`.
        fn url_key(key: impl Into<String>);
        /// Override key generation as in PHP's `Builder::keyGenerator`.
        fn key_generator(generator: Arc<dyn UrlKeyGenerator>);
        /// Select an explicit seed as in PHP's `Builder::generateKeyUsing`.
        fn generate_key_using(seed: u64);
        /// Set whether the link is single-use as in PHP's `Builder::singleUse`.
        fn single_use(enabled: bool);
        /// Set HTTPS enforcement as in PHP's `Builder::secure`.
        fn secure(enabled: bool);
        /// Set query forwarding as in PHP's `Builder::forwardQueryParams`.
        fn forward_query_params(enabled: bool);
        /// Set visit tracking as in PHP's `Builder::trackVisits`.
        fn track_visits(enabled: bool);
        /// Set IP tracking as in PHP's `Builder::trackIPAddress`.
        fn track_ip_address(enabled: bool);
        /// Set OS tracking as in PHP's `Builder::trackOperatingSystem`.
        fn track_operating_system(enabled: bool);
        /// Set OS version tracking as in PHP's `Builder::trackOperatingSystemVersion`.
        fn track_operating_system_version(enabled: bool);
        /// Set browser tracking as in PHP's `Builder::trackBrowser`.
        fn track_browser(enabled: bool);
        /// Set browser version tracking as in PHP's `Builder::trackBrowserVersion`.
        fn track_browser_version(enabled: bool);
        /// Set referer tracking as in PHP's `Builder::trackRefererURL`.
        fn track_referer_url(enabled: bool);
        /// Set device tracking as in PHP's `Builder::trackDeviceType`.
        fn track_device_type(enabled: bool);
        /// Set the response status as in PHP's `Builder::redirectStatusCode`.
        fn redirect_status_code(code: i32);
        /// Set activation as in PHP's `Builder::activateAt`.
        fn activate_at(time: Timestamp);
        /// Set expiration as in PHP's `Builder::deactivateAt`.
        fn deactivate_at(time: Timestamp);
        /// Customize the attributes before insertion, as in PHP's `Builder::beforeCreate`.
        fn before_create(callback: impl Fn(&mut NewShortUrl) + Send + Sync + 'static);
    }

    /// Apply the selected branch as in PHP's `Builder::when`.
    pub fn when(
        self,
        condition: bool,
        yes: impl FnOnce(Self) -> Self,
        no: impl FnOnce(Self) -> Self,
    ) -> Self {
        if condition { yes(self) } else { no(self) }
    }

    /// Apply the first branch when false, as in PHP's `Builder::unless`.
    pub fn unless(
        self,
        condition: bool,
        yes: impl FnOnce(Self) -> Self,
        no: impl FnOnce(Self) -> Self,
    ) -> Self {
        self.when(!condition, yes, no)
    }

    /// Clear per-link options as in PHP's `Builder::resetOptions`.
    pub fn reset_options(&mut self) -> &mut Self {
        self.builder.reset_options();
        self
    }

    /// Read the route prefix as in PHP's `Builder::prefix`.
    pub fn prefix(&self) -> Option<String> {
        self.builder.prefix().filter(|prefix| !prefix.is_empty())
    }

    /// Read the middleware labels as in PHP's `Builder::middleware`.
    pub fn middleware(&self) -> &[String] {
        self.builder.middleware()
    }

    /// Build attributes without saving as in PHP's `Builder::toArray`.
    pub fn to_attributes(&self) -> Result<NewShortUrl, ShortUrlError> {
        self.builder.to_attributes(now().map_err(store_error)?)
    }

    /// Save this link as in PHP's `Builder::make`.
    pub async fn make(self) -> Result<ShortUrl, ShortUrlError> {
        self.store.create(self.builder).await
    }
}
