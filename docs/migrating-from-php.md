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

| Ability | Rust behavior |
| --- | --- |
| `config.factories` | Construct typed records in tests or use `ShortUrlService::builder()`. |
| `config.allowed_url_schemes` | Configure only HTTP and HTTPS. Destinations require an absolute URL with a host and reject credentials and control bytes. |
| `key_generator.default` | Unseeded keys use the operating system CSPRNG and bounded collision retries at lookup and insertion. |
| `key_generator.seed_zero` | An explicit seed of zero is encoded with Hashids. Omit the seed to generate a random key. Non-zero seeds match the pinned Hashids fixtures. |
| `builder.redirect_status_code` | Use `301`, `302`, `303`, `307`, or `308`. The allowlist applies during creation, after callbacks, and on redirect. |
| `controller.forward_query_params` | Forwarded form pairs preserve their order, repeated names, and supplied array indexes, and are appended before the destination fragment. Review how your destination handles repeated names. |
| `user_agent.parse` | The default parser uses bounded token matching for common browsers, operating systems, and bots. Register a custom `UserAgentDriver` to cover more clients. |
| `config.middleware` | Attach typed middleware through `ShortUrlServiceProvider::with_middleware`. Unattached names in `ShortUrlConfig.middleware` cause boot to fail. |
| `controller.head_method` | Use GET to follow a link. HEAD returns `405 Method Not Allowed` without creating a visit or consuming a single-use link. |
| `exceptions.contract` | Match typed, non-exhaustive `ShortUrlError` variants. |
| `provider.publishing` | Register migrations with `ShortUrlServiceProvider` or `migrations()`. Configure `ShortUrlSettings` with `SHORT_URL_*` environment variables. |
| `resolver.single_use_redemption` | Keep `short_urls.redeemed_at` when importing links or pruning visit history. Run `migrate` or `ShortUrlService::backfill_redeemed_at().await` after importing legacy rows so redeemed links stay exhausted. |
| `config.validation` | Enforces HTTP(S)-only schemes, distinct URL-safe alphabet characters, worst-case encoded key length within 255 bytes, base URLs without queries or fragments, and a non-zero retry budget. |
| `builder.url_key` | Rejects empty keys, control bytes, `/` or `\` separators, `.`/`..` segments, and encoded values over 255 bytes. |
| `builder.before_create` | Revalidates callback output before saving and runs per attempt if automatic random key generation retries a collision. |
| `resolver.track_visit` | Drops IP and User-Agent fields over 255 bytes (and Referer values over 2048 bytes) or containing control bytes so redirects still complete under strict SQL column limits. |

## Practical migration notes

- **Boolean setters take an explicit `bool`:** Rust does not have default function arguments, so PHP's `->singleUse()` becomes `.single_use(true)` and `->trackIPAddress(false)` becomes `.track_ip_address(false)`.
- **Root-level redirect routes:** Set `SHORT_URL_PREFIX=/` or `SHORT_URL_PREFIX=none` (or `config.prefix = None`) to register `/{shortURLKey}` without a prefix.
- **Database feature selection:** The adapter enables `postgres` by default. For SQLite or MySQL, set `default-features = false` and enable `sqlite` or `mysql`.
- **HTTPS upgrade scope:** When `enforce_https` or `secure(true)` is active, only the destination URL's own scheme is upgraded from `http` to `https`; `http://` text inside query parameters is left intact.
- **Callbacks:** `to_attributes()` prepares attributes without invoking `before_create`. `make().await` invokes the callback and revalidates changes before saving.
- **Existing schemas:** Ensure `default_short_url` is text and `redeemed_at` is a nullable timestamp before switching an existing database to the Rust adapter. The bundled migration `2026_12_14_000003_backfill_single_use_redeemed_at` and `ShortUrlService::backfill_redeemed_at().await` populate `redeemed_at` from existing visits before pruning visit history.
- **Route identity:** Laravel for Rust identifies routes by handler function (`handle_redirect`) rather than PHP's string name `short-url.invoke`.
