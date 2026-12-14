# Configuration

Configure `laravel-rust-short-url` through `SHORT_URL_*` environment variables or programmatic `ShortUrlConfig` overrides on `ShortUrlServiceProvider`.

## Environment variables

`ShortUrlServiceProvider` registers `ShortUrlSettings` as a Laravel configuration section. Every key defaults to the same value as PHP's `config/short-url.php`:

| Variable | Default | Description |
| --- | --- | --- |
| `SHORT_URL_PREFIX` | `/short` | Public route prefix. Set to `/` or `none` to mount at `/{shortURLKey}`. |
| `SHORT_URL_CONNECTION` | *(unset)* | Named database connection. Unset or empty uses the default connection. |
| `SHORT_URL_DISABLE_DEFAULT_ROUTE` | `false` | When `true`, skips automatic registration of the default redirect route. |
| `SHORT_URL_DEFAULT_URL` | *(unset)* | Public base URL for `default_short_url`. Falls back to `APP_URL`. |
| `SHORT_URL_FORWARD_QUERY_PARAMS` | `false` | Forward incoming query parameters to the destination by default. |
| `SHORT_URL_ENFORCE_HTTPS` | `true` | Upgrade `http://` destinations to `https://` when creating links. |
| `SHORT_URL_KEY_LENGTH` | `5` | Generated key length. Must be at least `3`. |
| `SHORT_URL_KEY_SALT` | `AshAllenDesign\ShortURL` | Salt used for explicit `generate_key_using(seed)` Hashids keys. |
| `SHORT_URL_ALPHABET` | `a-zA-Z1-90` (62 chars) | Key alphabet. Must contain at least 16 distinct URL-safe ASCII characters. |
| `SHORT_URL_TRACK_VISITS` | `true` | Record visit metadata by default. |
| `SHORT_URL_TRACK_IP_ADDRESS` | `true` | Store visitor IP addresses when visit tracking is enabled. |
| `SHORT_URL_TRACK_OPERATING_SYSTEM` | `true` | Store parsed operating system name when visit tracking is enabled. |
| `SHORT_URL_TRACK_OPERATING_SYSTEM_VERSION` | `true` | Store parsed operating system version when visit tracking is enabled. |
| `SHORT_URL_TRACK_BROWSER` | `true` | Store parsed browser name when visit tracking is enabled. |
| `SHORT_URL_TRACK_BROWSER_VERSION` | `true` | Store parsed browser version when visit tracking is enabled. |
| `SHORT_URL_TRACK_REFERER_URL` | `true` | Store sanitized `Referer` header when visit tracking is enabled. |
| `SHORT_URL_TRACK_DEVICE_TYPE` | `true` | Store parsed device category (`mobile`, `desktop`, `tablet`, `robot`). |
| `SHORT_URL_VALIDATE_CONFIG` | `false` | Validate configuration during application boot and fail fast on invalid values. |
| `SHORT_URL_MIGRATIONS` | `true` | Register the bundled migrations automatically. |

## Programmatic configuration

Pass a `ShortUrlConfig` directly to `ShortUrlServiceProvider::config` when you want code-driven defaults, custom retry budgets, or restricted schemes such as HTTPS-only destinations:

```rust
use laravel::foundation::Application;
use laravel_rust_short_url::{ShortUrlConfig, ShortUrlServiceProvider};

fn configure_https_only() -> laravel::foundation::ApplicationBuilder {
    let mut config = ShortUrlConfig::default();
    config.prefix = Some("/go".to_owned());
    config.allowed_url_schemes = vec!["https://".to_owned()];
    config.key_length = 8;
    config.max_key_generation_attempts = 32;
    config.tracking.fields.ip_address = false;
    config.validate_config = true;

    Application::configure().with_providers(move |providers| {
        providers.add(ShortUrlServiceProvider::new().config(config.clone()));
    })
}
```

## Allowed URL schemes

`ShortUrlConfig::allowed_url_schemes` accepts `"http://"`, `"https://"`, or `["https://"]` alone. Any other scheme or an empty list fails `ShortUrlConfig::validate()` with `ShortUrlError::ConfigValidation`.

## Custom key generators, User-Agent drivers, and middleware

`ShortUrlServiceProvider` provides typed hooks for every extension point:

- `with_key_generator(Arc<dyn UrlKeyGenerator>)` replaces the default `CsprngKeyGenerator`.
- `with_user_agent_driver(Arc<dyn UserAgentDriver>)` replaces `DefaultUserAgentDriver`.
- `with_middleware(middleware)` attaches Laravel middleware to the redirect route.
- `without_migrations()` skips automatic migration registration so you can call `laravel_rust_short_url::migrations()` in your own migration list.

## Boot-time validation

Enable `SHORT_URL_VALIDATE_CONFIG=true` (or `config.validate_config = true`) in production so invalid lengths, empty salts, malformed base URLs, or unsupported schemes fail during `Application::boot` instead of on the first link creation request.
