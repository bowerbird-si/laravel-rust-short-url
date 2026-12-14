use laravel::config::Section;

use crate::ShortUrlConfig;

/// Environment settings for PHP's `config/short-url.php`.
///
/// ```
/// use laravel::config::Env;
/// use laravel_rust_short_url::ShortUrlSettings;
///
/// let settings = ShortUrlSettings::from_env(&Env::default());
/// assert_eq!(settings.prefix, "/short");
/// ```
#[derive(Clone, Debug, Section)]
pub struct ShortUrlSettings {
    /// Public redirect route prefix. Set it to `/` or `none` for a root route.
    #[env("SHORT_URL_PREFIX", default = "/short")]
    pub prefix: String,
    /// Named database connection. An empty value selects the default connection.
    #[env("SHORT_URL_CONNECTION")]
    pub connection: Option<String>,
    /// Disable automatic redirect route registration.
    #[env("SHORT_URL_DISABLE_DEFAULT_ROUTE", default = false)]
    pub disable_default_route: bool,
    /// Override the application URL when building public links.
    #[env("SHORT_URL_DEFAULT_URL")]
    pub default_url: Option<String>,
    /// Forward the request query string by default.
    #[env("SHORT_URL_FORWARD_QUERY_PARAMS", default = false)]
    pub forward_query_params: bool,
    /// Rewrite HTTP destinations to HTTPS by default.
    #[env("SHORT_URL_ENFORCE_HTTPS", default = true)]
    pub enforce_https: bool,
    /// Length of generated keys.
    #[env("SHORT_URL_KEY_LENGTH", default = 5)]
    pub key_length: usize,
    /// Salt for explicitly seeded Hashids keys.
    #[env("SHORT_URL_KEY_SALT", default = "AshAllenDesign\\ShortURL")]
    pub key_salt: String,
    /// Alphabet used to generate keys.
    #[env(
        "SHORT_URL_ALPHABET",
        default = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890"
    )]
    pub alphabet: String,
    /// Record visit metadata by default.
    #[env("SHORT_URL_TRACK_VISITS", default = true)]
    pub track_visits: bool,
    /// Include the client IP address when tracking visits.
    #[env("SHORT_URL_TRACK_IP_ADDRESS", default = true)]
    pub track_ip_address: bool,
    /// Include the parsed operating system when tracking visits.
    #[env("SHORT_URL_TRACK_OPERATING_SYSTEM", default = true)]
    pub track_operating_system: bool,
    /// Include the parsed operating system version when tracking visits.
    #[env("SHORT_URL_TRACK_OPERATING_SYSTEM_VERSION", default = true)]
    pub track_operating_system_version: bool,
    /// Include the parsed browser when tracking visits.
    #[env("SHORT_URL_TRACK_BROWSER", default = true)]
    pub track_browser: bool,
    /// Include the parsed browser version when tracking visits.
    #[env("SHORT_URL_TRACK_BROWSER_VERSION", default = true)]
    pub track_browser_version: bool,
    /// Include the Referer header when tracking visits.
    #[env("SHORT_URL_TRACK_REFERER_URL", default = true)]
    pub track_referer_url: bool,
    /// Include the parsed device category when tracking visits.
    #[env("SHORT_URL_TRACK_DEVICE_TYPE", default = true)]
    pub track_device_type: bool,
    /// Validate the settings when the application boots.
    #[env("SHORT_URL_VALIDATE_CONFIG", default = false)]
    pub validate_config: bool,
    /// Register the bundled migrations with the application.
    #[env("SHORT_URL_MIGRATIONS", default = true)]
    pub migrations: bool,
}

impl ShortUrlSettings {
    /// Convert the Laravel configuration section to PHP's short URL settings.
    ///
    /// ```
    /// use laravel::config::Env;
    /// use laravel_rust_short_url::{ShortUrlConfig, ShortUrlSettings};
    ///
    /// let settings = ShortUrlSettings::from_env(&Env::default());
    /// assert_eq!(settings.to_core_config(), ShortUrlConfig::default());
    /// ```
    pub fn to_core_config(&self) -> ShortUrlConfig {
        let mut config = ShortUrlConfig::default();
        config.prefix = nonempty(Some(&self.prefix))
            .filter(|prefix| !prefix.trim_matches('/').is_empty() && !prefix.eq_ignore_ascii_case("none"));
        config.connection = nonempty(self.connection.as_deref());
        config.default_url = nonempty(self.default_url.as_deref());
        config.disable_default_route = self.disable_default_route;
        config.forward_query_params = self.forward_query_params;
        config.enforce_https = self.enforce_https;
        config.key_length = self.key_length;
        config.key_salt = self.key_salt.clone();
        config.alphabet = self.alphabet.clone();
        config.tracking.default_enabled = self.track_visits;
        config.tracking.fields.ip_address = self.track_ip_address;
        config.tracking.fields.operating_system = self.track_operating_system;
        config.tracking.fields.operating_system_version = self.track_operating_system_version;
        config.tracking.fields.browser = self.track_browser;
        config.tracking.fields.browser_version = self.track_browser_version;
        config.tracking.fields.referer_url = self.track_referer_url;
        config.tracking.fields.device_type = self.track_device_type;
        config.validate_config = self.validate_config;
        config
    }
}

fn nonempty(value: Option<&str>) -> Option<String> {
    value.filter(|value| !value.is_empty()).map(str::to_owned)
}
