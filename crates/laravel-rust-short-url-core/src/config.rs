//! Settings corresponding to PHP's `config/short-url.php`.

use crate::{ShortUrlError, url::validate_redirect_destination};

/// Settings from PHP's `short-url` configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ShortUrlConfig {
    /// PHP's `prefix` route setting.
    pub prefix: Option<String>,
    /// PHP's `connection` storage setting.
    pub connection: Option<String>,
    /// Names of the typed middleware attached to the redirect route.
    pub middleware: Vec<String>,
    /// PHP's `disable_default_route` setting.
    pub disable_default_route: bool,
    /// PHP's `default_url` public base URL override.
    pub default_url: Option<String>,
    /// PHP's `forward_query_params` default.
    pub forward_query_params: bool,
    /// PHP's `enforce_https` default.
    pub enforce_https: bool,
    /// PHP's `allowed_url_schemes`, limited to HTTP(S) prefixes.
    pub allowed_url_schemes: Vec<String>,
    /// PHP's `key_length`, also used for random keys.
    pub key_length: usize,
    /// PHP's `key_salt` for explicitly seeded Hashids.
    pub key_salt: String,
    /// PHP's `alphabet` for generated keys.
    pub alphabet: String,
    /// PHP's `tracking` defaults.
    pub tracking: TrackingConfig,
    /// PHP's `validate_config` framework startup setting.
    pub validate_config: bool,
    /// Maximum number of attempts to produce a key absent from storage.
    pub max_key_generation_attempts: usize,
}

/// Default visit tracking options from PHP's `short-url.tracking`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TrackingConfig {
    /// PHP's `tracking.default_enabled` setting.
    pub default_enabled: bool,
    /// PHP's `tracking.fields` settings.
    pub fields: TrackingFieldsConfig,
}

/// Per-field recording flags from PHP's `short-url.tracking.fields`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TrackingFieldsConfig {
    /// Include the request IP address.
    pub ip_address: bool,
    /// Include the parsed operating system.
    pub operating_system: bool,
    /// Include the parsed operating system version.
    pub operating_system_version: bool,
    /// Include the parsed browser.
    pub browser: bool,
    /// Include the parsed browser version.
    pub browser_version: bool,
    /// Include the request referer.
    pub referer_url: bool,
    /// Include the parsed device category.
    pub device_type: bool,
}

impl Default for ShortUrlConfig {
    fn default() -> Self {
        Self {
            prefix: Some("/short".into()),
            connection: None,
            middleware: Vec::new(),
            disable_default_route: false,
            default_url: None,
            forward_query_params: false,
            enforce_https: true,
            allowed_url_schemes: vec!["http://".into(), "https://".into()],
            key_length: 5,
            key_salt: "AshAllenDesign\\ShortURL".into(),
            alphabet: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890".into(),
            tracking: TrackingConfig::default(),
            validate_config: false,
            max_key_generation_attempts: 16,
        }
    }
}

impl Default for TrackingConfig {
    fn default() -> Self {
        Self {
            default_enabled: true,
            fields: TrackingFieldsConfig::default(),
        }
    }
}

impl Default for TrackingFieldsConfig {
    fn default() -> Self {
        Self {
            ip_address: true,
            operating_system: true,
            operating_system_version: true,
            browser: true,
            browser_version: true,
            referer_url: true,
            device_type: true,
        }
    }
}

pub(crate) fn config_error(field: &str, message: impl Into<String>) -> ShortUrlError {
    ShortUrlError::ConfigValidation {
        field: field.into(),
        message: message.into(),
    }
}

pub(crate) fn validate_key_settings(length: usize, salt: &str, alphabet: &str) -> Result<(), ShortUrlError> {
    if length < 3 {
        return Err(config_error(
            "key_length",
            "The short-url.key_length field must be at least 3.",
        ));
    }
    let encoded_bytes_per_symbol = if alphabet.contains('~') { 3 } else { 1 };
    if length.saturating_mul(encoded_bytes_per_symbol) > 255 {
        return Err(config_error(
            "key_length",
            "The encoded key can exceed the 255-byte storage limit.",
        ));
    }
    if salt.trim().is_empty() {
        return Err(config_error(
            "key_salt",
            "The short-url.key_salt field is required.",
        ));
    }

    let mut seen = [false; 128];
    if alphabet.len() < 16
        || !alphabet.bytes().all(|byte| {
            (byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~'))
                && !std::mem::replace(&mut seen[usize::from(byte)], true)
        })
    {
        return Err(config_error(
            "alphabet",
            "Expected at least 16 distinct ASCII URL-safe characters.",
        ));
    }
    Ok(())
}

pub(crate) fn validate_base_url(field: &str, base_url: &str) -> Result<String, ShortUrlError> {
    if base_url.contains(['?', '#']) {
        return Err(config_error(
            field,
            "Base URLs cannot contain a query or fragment.",
        ));
    }
    validate_redirect_destination(base_url).map_err(|error| config_error(field, error.to_string()))
}

impl ShortUrlConfig {
    /// Checks PHP's `Validation::validateConfig` settings and the core's key and HTTP(S) constraints.
    ///
    /// ```
    /// use laravel_rust_short_url_core::ShortUrlConfig;
    ///
    /// assert!(ShortUrlConfig::default().validate().is_ok());
    /// ```
    pub fn validate(&self) -> Result<(), ShortUrlError> {
        validate_key_settings(self.key_length, &self.key_salt, &self.alphabet)?;
        if self.allowed_url_schemes.is_empty() {
            return Err(config_error(
                "allowed_url_schemes",
                "The short-url.allowed_url_schemes field is required.",
            ));
        }
        if self
            .allowed_url_schemes
            .iter()
            .any(|scheme| !matches!(scheme.as_str(), "http://" | "https://"))
        {
            return Err(config_error(
                "allowed_url_schemes",
                "Only http:// and https:// may be configured.",
            ));
        }
        if let Some(base_url) = &self.default_url {
            validate_base_url("default_url", base_url)?;
        }
        if self.max_key_generation_attempts == 0 {
            return Err(config_error(
                "max_key_generation_attempts",
                "Expected at least one attempt.",
            ));
        }
        Ok(())
    }
}

/// Trims leading and trailing slashes as PHP's `Builder::prefix` does.
pub fn normalize_prefix(prefix: Option<&str>) -> Option<String> {
    prefix.map(|prefix| prefix.trim_matches('/').to_owned())
}

/// Builds the redirect route path used by PHP's `Builder::routes`.
pub fn route_path(prefix: Option<&str>) -> String {
    build_default_short_url("", prefix, "{shortURLKey}")
}

/// Joins a public base, optional prefix, and encoded key as PHP's `Builder::buildDefaultShortUrl` does.
pub fn build_default_short_url(base_url: &str, prefix: Option<&str>, url_key: &str) -> String {
    let base = base_url.trim_end_matches('/');
    match prefix
        .map(|prefix| prefix.trim_matches('/'))
        .filter(|prefix| !prefix.is_empty())
    {
        Some(prefix) => format!("{base}/{prefix}/{url_key}"),
        None => format!("{base}/{url_key}"),
    }
}
