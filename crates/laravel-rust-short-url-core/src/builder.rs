//! Framework-free equivalent of PHP's `Builder`.

use std::sync::Arc;

use crate::{
    CsprngKeyGenerator, NewShortUrl, ShortUrlConfig, ShortUrlError, Timestamp, UrlKeyGenerator,
    config::{build_default_short_url, normalize_prefix, validate_base_url},
    url::{encode_url_key, validate_destination_url, validate_encoded_key, validate_redirect_status_code},
};

type BeforeCreate = dyn Fn(&mut NewShortUrl) + Send + Sync;

#[derive(Default)]
struct Options {
    destination_url: Option<String>,
    single_use: bool,
    secure: Option<bool>,
    forward_query_params: Option<bool>,
    track_visits: Option<bool>,
    track_ip_address: Option<bool>,
    track_operating_system: Option<bool>,
    track_operating_system_version: Option<bool>,
    track_browser: Option<bool>,
    track_browser_version: Option<bool>,
    track_referer_url: Option<bool>,
    track_device_type: Option<bool>,
    url_key: Option<String>,
    key_generator: Option<Arc<dyn UrlKeyGenerator>>,
    redirect_status_code: Option<i32>,
    activate_at: Option<Timestamp>,
    deactivate_at: Option<Timestamp>,
    seed: Option<u64>,
    before_create: Option<Box<BeforeCreate>>,
}

/// Prepares short-link attributes as PHP's `Builder` does. The adapter persists them.
pub struct ShortUrlBuilder {
    config: ShortUrlConfig,
    base_url: String,
    default_generator: CsprngKeyGenerator,
    options: Options,
}

impl ShortUrlBuilder {
    /// Creates a builder using PHP's `short-url` and `app.url` settings.
    pub fn new(config: ShortUrlConfig, app_url: impl Into<String>) -> Result<Self, ShortUrlError> {
        config.validate()?;
        let base_url = match &config.default_url {
            Some(url) => validate_base_url("default_url", url)?,
            None => validate_base_url("app_url", &app_url.into())?,
        };
        let default_generator =
            CsprngKeyGenerator::new(&config.key_salt, config.key_length, &config.alphabet)?;
        Ok(Self {
            config,
            base_url,
            default_generator,
            options: Options::default(),
        })
    }

    /// Sets the target URL as PHP's `Builder::destinationUrl` does.
    pub fn destination_url(mut self, url: impl Into<String>) -> Self {
        self.options.destination_url = Some(url.into());
        self
    }

    /// Sets an explicit key as PHP's `Builder::urlKey` does. It takes precedence over a seed.
    pub fn url_key(mut self, key: impl Into<String>) -> Self {
        self.options.url_key = Some(key.into());
        self
    }

    /// Overrides the generator as PHP's `Builder::keyGenerator` does.
    pub fn key_generator(mut self, generator: Arc<dyn UrlKeyGenerator>) -> Self {
        self.options.key_generator = Some(generator);
        self
    }

    /// Sets the explicit seed as PHP's `Builder::generateKeyUsing` does.
    pub fn generate_key_using(mut self, seed: u64) -> Self {
        self.options.seed = Some(seed);
        self
    }

    /// Sets a creation callback as PHP's `Builder::beforeCreate` does.
    ///
    /// Set `url_key` to an encoded segment when changing it here.
    pub fn before_create<F>(mut self, callback: F) -> Self
    where
        F: Fn(&mut NewShortUrl) + Send + Sync + 'static,
    {
        self.options.before_create = Some(Box::new(callback));
        self
    }

    /// Applies a builder transformation as PHP's `Builder::when` does.
    pub fn when<T, E>(self, condition: bool, then_fn: T, else_fn: E) -> Self
    where
        T: FnOnce(Self) -> Self,
        E: FnOnce(Self) -> Self,
    {
        if condition { then_fn(self) } else { else_fn(self) }
    }

    /// Applies a builder transformation as PHP's `Builder::unless` does.
    pub fn unless<T, E>(self, condition: bool, then_fn: T, else_fn: E) -> Self
    where
        T: FnOnce(Self) -> Self,
        E: FnOnce(Self) -> Self,
    {
        self.when(!condition, then_fn, else_fn)
    }

    /// Clears all per-link settings as PHP's `Builder::resetOptions` does.
    pub fn reset_options(&mut self) -> &mut Self {
        self.options = Options::default();
        self
    }

    /// Returns the normalized route prefix as PHP's `Builder::prefix` does.
    pub fn prefix(&self) -> Option<String> {
        normalize_prefix(self.config.prefix.as_deref())
    }

    /// Returns the configured route middleware as PHP's `Builder::middleware` does.
    pub fn middleware(&self) -> &[String] {
        &self.config.middleware
    }

    /// Sets this link option as PHP's `Builder::singleUse` does.
    pub fn single_use(mut self, is_single_use: bool) -> Self {
        self.options.single_use = is_single_use;
        self
    }

    /// Sets this link option as PHP's `Builder::secure` does.
    pub fn secure(mut self, is_secure: bool) -> Self {
        self.options.secure = Some(is_secure);
        self
    }

    /// Sets this link option as PHP's `Builder::forwardQueryParams` does.
    pub fn forward_query_params(mut self, forward: bool) -> Self {
        self.options.forward_query_params = Some(forward);
        self
    }

    /// Sets this link option as PHP's `Builder::trackVisits` does.
    pub fn track_visits(mut self, track: bool) -> Self {
        self.options.track_visits = Some(track);
        self
    }

    /// Sets this link option as PHP's `Builder::trackIPAddress` does.
    pub fn track_ip_address(mut self, track: bool) -> Self {
        self.options.track_ip_address = Some(track);
        self
    }

    /// Sets this link option as PHP's `Builder::trackOperatingSystem` does.
    pub fn track_operating_system(mut self, track: bool) -> Self {
        self.options.track_operating_system = Some(track);
        self
    }

    /// Sets this link option as PHP's `Builder::trackOperatingSystemVersion` does.
    pub fn track_operating_system_version(mut self, track: bool) -> Self {
        self.options.track_operating_system_version = Some(track);
        self
    }

    /// Sets this link option as PHP's `Builder::trackBrowser` does.
    pub fn track_browser(mut self, track: bool) -> Self {
        self.options.track_browser = Some(track);
        self
    }

    /// Sets this link option as PHP's `Builder::trackBrowserVersion` does.
    pub fn track_browser_version(mut self, track: bool) -> Self {
        self.options.track_browser_version = Some(track);
        self
    }

    /// Sets this link option as PHP's `Builder::trackRefererURL` does.
    pub fn track_referer_url(mut self, track: bool) -> Self {
        self.options.track_referer_url = Some(track);
        self
    }

    /// Sets this link option as PHP's `Builder::trackDeviceType` does.
    pub fn track_device_type(mut self, track: bool) -> Self {
        self.options.track_device_type = Some(track);
        self
    }

    /// Sets this link option as PHP's `Builder::redirectStatusCode` does.
    pub fn redirect_status_code(mut self, code: i32) -> Self {
        self.options.redirect_status_code = Some(code);
        self
    }

    /// Sets this link option as PHP's `Builder::activateAt` does.
    pub fn activate_at(mut self, activation_time: Timestamp) -> Self {
        self.options.activate_at = Some(activation_time);
        self
    }

    /// Sets this link option as PHP's `Builder::deactivateAt` does.
    pub fn deactivate_at(mut self, deactivation_time: Timestamp) -> Self {
        self.options.deactivate_at = Some(deactivation_time);
        self
    }

    /// Returns whether PHP's builder was given an explicit key or an explicit seed.
    ///
    /// An explicitly selected key must fail on a storage collision.
    ///
    /// ```
    /// # use laravel_rust_short_url_core::{ShortUrlBuilder, ShortUrlConfig, ShortUrlError};
    /// # fn main() -> Result<(), ShortUrlError> {
    /// let builder = ShortUrlBuilder::new(ShortUrlConfig::default(), "https://example.test")?;
    /// assert!(builder.generate_key_using(42).has_fixed_key());
    /// # Ok(())
    /// # }
    /// ```
    pub fn has_fixed_key(&self) -> bool {
        self.options.url_key.is_some() || self.options.seed.is_some()
    }

    /// Builds validated attributes as in PHP's `Builder::toArray`.
    ///
    /// Check key availability and enforce uniqueness when persisting these attributes.
    pub fn to_attributes(&self, now: Timestamp) -> Result<NewShortUrl, ShortUrlError> {
        let options = &self.options;
        let destination = options
            .destination_url
            .as_deref()
            .filter(|value| !value.is_empty())
            .ok_or(ShortUrlError::MissingDestinationUrl)?;
        let secure = options.secure.unwrap_or(self.config.enforce_https);
        let destination_url =
            validate_destination_url(destination, &self.config.allowed_url_schemes, secure)?;
        let redirect_status_code =
            validate_redirect_status_code(options.redirect_status_code.unwrap_or(301))?;
        let activated_at = options.activate_at.unwrap_or(now);
        validate_window(activated_at, options.deactivate_at, now)?;

        let generator = options
            .key_generator
            .as_deref()
            .unwrap_or(&self.default_generator);
        let url_key = match &options.url_key {
            Some(key) => encode_url_key(key)?,
            None => encode_url_key(&generator.generate_key_using(options.seed)?)?,
        };
        let default_short_url =
            build_default_short_url(&self.base_url, self.config.prefix.as_deref(), &url_key);
        let tracking = &self.config.tracking;
        Ok(NewShortUrl {
            destination_url,
            default_short_url,
            url_key,
            single_use: options.single_use,
            forward_query_params: options
                .forward_query_params
                .unwrap_or(self.config.forward_query_params),
            track_visits: options.track_visits.unwrap_or(tracking.default_enabled),
            redirect_status_code,
            track_ip_address: options.track_ip_address.unwrap_or(tracking.fields.ip_address),
            track_operating_system: options
                .track_operating_system
                .unwrap_or(tracking.fields.operating_system),
            track_operating_system_version: options
                .track_operating_system_version
                .unwrap_or(tracking.fields.operating_system_version),
            track_browser: options.track_browser.unwrap_or(tracking.fields.browser),
            track_browser_version: options
                .track_browser_version
                .unwrap_or(tracking.fields.browser_version),
            track_referer_url: options.track_referer_url.unwrap_or(tracking.fields.referer_url),
            track_device_type: options.track_device_type.unwrap_or(tracking.fields.device_type),
            activated_at,
            deactivated_at: options.deactivate_at,
        })
    }

    /// Builds the attributes for PHP's `Builder::make` and validates any changes from `before_create`.
    pub fn build_for_create(&self, now: Timestamp) -> Result<NewShortUrl, ShortUrlError> {
        let mut attributes = self.to_attributes(now)?;
        if let Some(callback) = &self.options.before_create {
            let original_destination = attributes.destination_url.clone();
            let original_key = attributes.url_key.clone();
            let original_short_url = attributes.default_short_url.clone();
            callback(&mut attributes);
            attributes.destination_url = if attributes.destination_url == original_destination {
                crate::url::validate_redirect_destination(&attributes.destination_url)?
            } else {
                validate_destination_url(
                    &attributes.destination_url,
                    &self.config.allowed_url_schemes,
                    self.options.secure.unwrap_or(self.config.enforce_https),
                )?
            };
            validate_redirect_status_code(i32::from(attributes.redirect_status_code))?;
            validate_encoded_key(&attributes.url_key)?;
            validate_window(attributes.activated_at, attributes.deactivated_at, now)?;
            if attributes.default_short_url == original_short_url && attributes.url_key != original_key {
                attributes.default_short_url = build_default_short_url(
                    &self.base_url,
                    self.config.prefix.as_deref(),
                    &attributes.url_key,
                );
            }
            attributes.default_short_url =
                validate_base_url("default_short_url", &attributes.default_short_url)?;
        }
        Ok(attributes)
    }
}

fn validate_window(
    activation: Timestamp,
    deactivation: Option<Timestamp>,
    now: Timestamp,
) -> Result<(), ShortUrlError> {
    if activation < now {
        return Err(ShortUrlError::ActivationInPast);
    }
    if let Some(end) = deactivation {
        if end < now {
            return Err(ShortUrlError::DeactivationInPast);
        }
        if end < activation {
            return Err(ShortUrlError::DeactivationBeforeActivation);
        }
    }
    Ok(())
}
