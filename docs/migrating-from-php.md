# Migrating from PHP

Side-by-side guide for moving from `ashallendesign/short-url` v8.6.0 in PHP Laravel to `laravel-rust-short-url` in Laravel for Rust 0.3.

## Quick comparison

PHP (`ashallendesign/short-url`):

```php
use AshAllenDesign\ShortURL\Facades\ShortURL;

$shortURL = ShortURL::destinationUrl('https://example.com/guide')
    ->singleUse()
    ->deactivateAt(now()->addHour())
    ->forwardQueryParams()
    ->trackIPAddress(false)
    ->make();
```

Rust (`laravel-rust-short-url`):

```rust
use jiff::SignedDuration;
use laravel::container;
use laravel_rust_short_url::{ShortUrl, ShortUrlService};

pub async fn create_link() -> laravel::Result<ShortUrl> {
    let service = container::resolve::<ShortUrlService>().await?;
    let expires_at = laravel::now()
        .timestamp()
        .checked_add(SignedDuration::from_hours(1))?;

    let link = service
        .builder()?
        .destination_url("https://example.com/guide")
        .single_use(true)
        .deactivate_at(expires_at)
        .forward_query_params(true)
        .track_ip_address(false)
        .make()
        .await?;

    Ok(link)
}
```

## API and configuration mapping

| PHP (`ashallendesign/short-url`) | Rust (`laravel-rust-short-url`) |
| --- | --- |
| `ShortURLProvider` | `ShortUrlServiceProvider` |
| `config/short-url.php` | `ShortUrlSettings` (`SHORT_URL_*` env vars) / `ShortUrlConfig` |
| `ShortURL::destinationUrl(...)` (Facade / `Builder`) | `ShortUrlService::builder()?.destination_url(...)` (`ShortUrlMaker`) |
| `Builder::make()` / `toArray()` / `resetOptions()` | `ShortUrlMaker::make().await` / `to_attributes()` / `reset_options()` |
| `Builder::when()` / `unless()` | `ShortUrlMaker::when()` / `unless()` |
| `Builder::beforeCreate($cb)` | `ShortUrlMaker::before_create(cb)` |
| `Builder::routes()` / `ShortURLController` | `register_routes(...)` / `handle_redirect` |
| `Resolver::handleVisit($request, $shortURL)` | `ShortUrlResolver::handle_visit(key, &visit).await` |
| `ShortURL::findByKey($key)` | `ShortUrlService::find_by_key(key).await` |
| `ShortURL::findByDestinationURL($url)` | `ShortUrlService::find_by_destination_url(url).await` |
| `$shortURL->visits` | `ShortUrlService::visits(&link).await` |
| `$shortURL->trackingEnabled()` / `trackingFields()` | `link.tracking_enabled()` / `link.tracking_fields()` |
| `$visit->shortURL` | `ShortUrlService::short_url(&visit).await` |
| `ShortURLVisit::DEVICE_TYPE_*` | `DeviceType::{Mobile, Desktop, Tablet, Robot}` |
| `ShortURLVisited` event | `ShortUrlVisited` (`#[derive(Event)]`) |
| `UrlKeyGenerator` interface | `UrlKeyGenerator` trait (`CsprngKeyGenerator`, `HashidsKeyGenerator`) |
| `UserAgentDriver` interface | `UserAgentDriver` trait (`DefaultUserAgentDriver`) |
| `Validation::validateConfig()` | `ShortUrlConfig::validate()` |
| `ShortURLException` / `ValidationException` | `ShortUrlError` (`#[non_exhaustive]`) |

## Deliberate differences from PHP

The three `diverged` rows in [`parity.toml`](../parity.toml) are:

1. **Factories (`config.factories`):** Rust does not use PHP Eloquent factory class-string maps. Construct `ShortUrl`, `NewShortUrl`, `ShortUrlVisit`, or `NewShortUrlVisit` directly in Rust tests or through `ShortUrlService::builder()`.
2. **Allowed URL schemes (`config.allowed_url_schemes`):** Destinations are restricted to validated absolute `http://` and `https://` URLs with a host, no embedded credentials, and no control bytes. Non-HTTP(S) schemes such as custom deep-link schemes are rejected both in configuration and at link creation.
3. **Default key generation (`key_generator.default`):** Unseeded keys are generated with an OS CSPRNG (`getrandom`) using rejection sampling over the configured alphabet with bounded collision retries (both pre-check and unique-constraint retry). Deterministic Hashids encoding remains available whenever you pass an explicit seed via `generate_key_using(seed)` or install `HashidsKeyGenerator`.

## Practical migration notes

- **Boolean setters take an explicit `bool`:** Rust does not have default function arguments, so PHP's `->singleUse()` becomes `.single_use(true)` and `->trackIPAddress(false)` becomes `.track_ip_address(false)`.
- **Root-level redirect routes:** Set `SHORT_URL_PREFIX=/` or `SHORT_URL_PREFIX=none` (or `config.prefix = None`) to register `/{shortURLKey}` without a prefix.
- **Database feature selection:** The adapter enables `postgres` by default. For SQLite or MySQL, set `default-features = false` and enable `sqlite` or `mysql`.
- **HTTPS upgrade scope:** When `enforce_https` or `secure(true)` is active, only the destination URL's own scheme is upgraded from `http` to `https`; `http://` text inside query parameters is left intact.
- **Fragment preservation:** When `forward_query_params` is enabled on a destination with a `#fragment`, forwarded query pairs are inserted before `#fragment`.
- **Callback re-validation:** Attributes modified inside `before_create` are re-validated (destination URL, redirect status code, and encoded key) before saving.
- **Route identity:** Laravel for Rust identifies routes by handler function (`handle_redirect`) rather than PHP's string name `short-url.invoke`.
