# Cookbook

End-to-end recipes for single-use invitations, campaign query forwarding with event listeners, custom routes with middleware, custom drivers, and framework-free core usage.

Every recipe on this page is backed by compiled integration tests in [`tests/docs_examples.rs`](../crates/laravel-rust-short-url/tests/docs_examples.rs).

## Single-use expiring invite without IP logging

### Goal

Issue a one-time invitation link that expires after an hour, never stores visitor IP addresses, and returns HTTP `404` on any second visit.

### Setup

Register `ShortUrlServiceProvider` and run the bundled migrations.

### Complete code

```rust
use jiff::SignedDuration;
use laravel::container;
use laravel_rust_short_url::{ShortUrl, ShortUrlService};

pub async fn create_invite(target: &str) -> laravel::Result<ShortUrl> {
    let service = container::resolve::<ShortUrlService>().await?;
    let expires_at = laravel::now()
        .timestamp()
        .checked_add(SignedDuration::from_hours(1))?;

    let link = service
        .builder()?
        .destination_url(target)
        .single_use(true)
        .redirect_status_code(302)
        .deactivate_at(expires_at)
        .track_visits(true)
        .track_ip_address(false)
        .make()
        .await?;

    Ok(link)
}
```

### How it works and pitfalls

- Use `302` (or `307`) rather than `301` for single-use or expiring links so browsers do not permanently cache the redirect. The adapter also sends `Cache-Control: private, no-store` for single-use and expiring links and for `404` responses.
- Even if `track_visits(false)` is set on a single-use link, the store still writes a minimal visit row containing only `short_url_id` and `visited_at` so single-use enforcement works without collecting visitor metadata.

## Forward campaign query parameters and listen for visits

### Goal

Forward UTM or referral query parameters from the short URL to the destination while recording each confirmed visit in an application listener.

### Setup

Register an event listener for `ShortUrlVisited` alongside `ShortUrlServiceProvider`.

### Complete code

```rust
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use laravel::{event::Event, foundation::Application};
use laravel_rust_short_url::{ShortUrlService, ShortUrlServiceProvider, ShortUrlVisited};

pub fn app_with_visit_counter(counter: Arc<AtomicUsize>) -> laravel::foundation::ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(ShortUrlServiceProvider::new());
        })
        .with_events(move |dispatcher, _| {
            let counter = Arc::clone(&counter);
            dispatcher.listen_at_dispatch(move |_event: Event<ShortUrlVisited>| {
                let counter = Arc::clone(&counter);
                async move {
                    counter.fetch_add(1, Ordering::SeqCst);
                    Ok::<(), laravel::Error>(())
                }
            });
        })
}

pub async fn create_campaign_link(service: &ShortUrlService) -> laravel::Result<String> {
    let link = service
        .builder()?
        .destination_url("https://example.com/pricing?plan=team#faq")
        .url_key("spring-offer")
        .forward_query_params(true)
        .make()
        .await?;
    Ok(link.default_short_url)
}
```

### How it works and pitfalls

- `ShortUrlVisited` fires via `after_commit`, so listeners only run after the visit row commits to the database.
- Incoming query parameters are form-encoded and inserted before `#faq`, producing `https://example.com/pricing?plan=team&ref=newsletter#faq` without letting query input alter the destination scheme, host, port, or path.

## Mount a custom redirect route with middleware

### Goal

Disable the default `/short/{shortURLKey}` route and mount `handle_redirect` under your own prefix and middleware group.

### Setup

Set `config.disable_default_route = true` and call `register_routes` during service registration.

### Complete code

```rust
use laravel::{
    foundation::Application,
    http::{Middleware, MiddlewareGroup, Next, Request, Response},
};
use laravel_rust_short_url::{ShortUrlConfig, ShortUrlServiceProvider, register_routes};

struct AuditRouteHeader;

impl Middleware for AuditRouteHeader {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        Ok(next
            .run(request)
            .await
            .with_header("x-short-url-route", "custom"))
    }
}

pub fn app_with_custom_route() -> laravel::foundation::ApplicationBuilder {
    let mut config = ShortUrlConfig::default();
    config.disable_default_route = true;
    config.prefix = Some("/go".to_owned());

    Application::configure()
        .with_providers(move |providers| {
            providers.add(ShortUrlServiceProvider::new().config(config.clone()));
        })
        .with_services(|app| {
            let mut middleware = MiddlewareGroup::new();
            middleware.append(AuditRouteHeader);
            register_routes(app, Some("/go"), middleware);
        })
}
```

### How it works and pitfalls

- If you mount `handle_redirect` directly on a `Router` instead of using `register_routes`, name the final path segment `{shortURLKey}` so the handler can extract the stored key.
- Keep `config.prefix` aligned with the mounted route prefix so `default_short_url` matches the public URL.

## Plug in a custom key generator and User-Agent driver

### Goal

Supply an application-defined `UrlKeyGenerator` (for example, prefixing generated keys by tenant) and a custom `UserAgentDriver`.

### Setup

Implement `UrlKeyGenerator` and `UserAgentDriver` and attach them to `ShortUrlServiceProvider`.

### Complete code

```rust
use std::sync::Arc;

use laravel::foundation::Application;
use laravel_rust_short_url::{
    CsprngKeyGenerator, DeviceType, ParsedUserAgent, ShortUrlError, ShortUrlServiceProvider,
    UrlKeyGenerator, UserAgentDriver,
};

struct PrefixedGenerator {
    inner: CsprngKeyGenerator,
}

impl UrlKeyGenerator for PrefixedGenerator {
    fn generate_random(&self) -> Result<String, ShortUrlError> {
        Ok(format!("t_{}", self.inner.generate_random()?))
    }

    fn generate_key_using(&self, seed: Option<u64>) -> Result<String, ShortUrlError> {
        Ok(format!("t_{}", self.inner.generate_key_using(seed)?))
    }
}

struct FixedUaDriver;

impl UserAgentDriver for FixedUaDriver {
    fn parse(&self, _user_agent: Option<&str>) -> ParsedUserAgent {
        let mut parsed = ParsedUserAgent::default();
        parsed.operating_system = Some("Linux".to_owned());
        parsed.browser = Some("CustomClient".to_owned());
        parsed.browser_version = Some("1.0".to_owned());
        parsed.device_type = Some(DeviceType::Desktop);
        parsed
    }
}

pub fn app_with_custom_drivers() -> Result<laravel::foundation::ApplicationBuilder, ShortUrlError> {
    let inner = CsprngKeyGenerator::new(
        "AshAllenDesign\\ShortURL",
        6,
        "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890",
    )?;
    let generator: Arc<dyn UrlKeyGenerator> = Arc::new(PrefixedGenerator { inner });
    let driver: Arc<dyn UserAgentDriver> = Arc::new(FixedUaDriver);

    Ok(Application::configure().with_providers(move |providers| {
        providers.add(
            ShortUrlServiceProvider::new()
                .with_key_generator(Arc::clone(&generator))
                .with_user_agent_driver(Arc::clone(&driver)),
        );
    }))
}
```

### How it works and pitfalls

- When `generate_random` returns a key that already exists in `short_urls`, `ShortUrlStore::create` retries up to `ShortUrlConfig::max_key_generation_attempts`. Make sure custom generators produce fresh keys on subsequent calls so retries converge.

## Use the framework-free core crate directly

### Goal

Validate destinations, generate CSPRNG keys with collision retries, and forward query parameters in a CLI, worker, or custom web service without depending on `laravel-rust`.

### Setup

Depend on `laravel-rust-short-url-core`.

### Complete code

```rust
use std::collections::HashSet;

use laravel_rust_short_url_core::{
    CsprngKeyGenerator, ShortUrlError,
    key_generator::generate_unique_key,
    url::{forward_query_params, validate_destination_url},
};

pub fn prepare_redirect(
    raw_destination: &str,
    incoming_query: Option<&str>,
    existing_keys: &HashSet<String>,
) -> Result<(String, String), ShortUrlError> {
    let destination =
        validate_destination_url(raw_destination, &["http://".into(), "https://".into()], true)?;
    let generator = CsprngKeyGenerator::new(
        "AshAllenDesign\\ShortURL",
        6,
        "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890",
    )?;
    let key = generate_unique_key(&generator, 16, |candidate| {
        Ok(existing_keys.contains(candidate))
    })?;
    let target = forward_query_params(&destination, incoming_query)?;
    Ok((key, target))
}
```

### How it works and pitfalls

- Always call `validate_redirect_destination` (or `forward_query_params`, which calls it internally) before emitting a `Location` header from stored data.
- Match on `ShortUrlError` variants with a wildcard arm because the error enum is `#[non_exhaustive]`.
