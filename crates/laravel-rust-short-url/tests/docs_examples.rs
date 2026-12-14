//! Compiled integration tests backing the cookbook recipes and `docs/home.toml` examples.
#![forbid(unsafe_code)]

use std::collections::HashSet;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use jiff::SignedDuration;
use laravel::{
    container,
    event::Event,
    foundation::Application,
    http::{Middleware, MiddlewareGroup, Next, Request, Response},
    testing::{MakesConsoleRequests, MakesHttpRequests},
};
use laravel_rust_short_url::{
    CsprngKeyGenerator, DeviceType, ParsedUserAgent, ShortUrl, ShortUrlConfig, ShortUrlError,
    ShortUrlService, ShortUrlServiceProvider, ShortUrlVisited, UrlKeyGenerator, UserAgentDriver,
    register_routes,
};
use laravel_rust_short_url_core::{
    key_generator::generate_unique_key,
    url::{forward_query_params, validate_destination_url},
};

async fn create_invite(target: &str) -> laravel::Result<ShortUrl> {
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

#[tokio::test]
async fn cookbook_single_use_invite_without_ip_logging() {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("APP_URL", "https://short.example.test")
        .with_providers(|providers| {
            providers.add(ShortUrlServiceProvider::new());
        })
        .create();
    app.command("migrate --force").await.assert_successful();

    let link = app
        .scope(|| async { create_invite("https://example.com/invite").await })
        .await
        .expect("invite creation succeeds");

    let first = app.get(format!("/short/{}", link.url_key)).await;
    first.assert_status(302);
    first.assert_header("location", "https://example.com/invite");
    first.assert_header("cache-control", "private, no-store");

    let second = app.get(format!("/short/{}", link.url_key)).await;
    second.assert_status(404);
    second.assert_header("cache-control", "private, no-store");

    let visits = app
        .scope(|| async {
            let service = container::resolve::<ShortUrlService>().await?;
            Ok::<_, laravel::Error>(service.visits(&link).await?)
        })
        .await
        .expect("visit lookup succeeds");
    assert_eq!(visits.len(), 1);
    assert_eq!(visits[0].ip_address, None);
}

#[tokio::test]
async fn cookbook_campaign_query_forwarding_and_event_listener() {
    let counter = Arc::new(AtomicUsize::new(0));
    let listener_counter = Arc::clone(&counter);

    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("APP_URL", "https://short.example.test")
        .with_providers(|providers| {
            providers.add(ShortUrlServiceProvider::new());
        })
        .with_events(move |dispatcher, _| {
            let counter = Arc::clone(&listener_counter);
            dispatcher.listen_at_dispatch(move |_event: Event<ShortUrlVisited>| {
                let counter = Arc::clone(&counter);
                async move {
                    counter.fetch_add(1, Ordering::SeqCst);
                    Ok::<(), laravel::Error>(())
                }
            });
        })
        .create();
    app.command("migrate --force").await.assert_successful();

    let short_url = app
        .scope(|| async {
            let service = container::resolve::<ShortUrlService>().await?;
            let link = service
                .builder()?
                .destination_url("https://example.com/pricing?plan=team#faq")
                .url_key("spring-offer")
                .forward_query_params(true)
                .make()
                .await?;
            Ok::<_, laravel::Error>(link.default_short_url)
        })
        .await
        .expect("campaign link succeeds");
    assert_eq!(short_url, "https://short.example.test/short/spring-offer");

    let response = app.get("/short/spring-offer?ref=newsletter").await;
    response.assert_status(301);
    response.assert_header(
        "location",
        "https://example.com/pricing?plan=team&ref=newsletter#faq",
    );
    assert_eq!(counter.load(Ordering::SeqCst), 1);
}

struct AuditRouteHeader;

impl Middleware for AuditRouteHeader {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        Ok(next.run(request).await.with_header("x-short-url-route", "custom"))
    }
}

#[tokio::test]
async fn cookbook_custom_route_with_middleware() {
    let mut config = ShortUrlConfig::default();
    config.disable_default_route = true;
    config.prefix = Some("/go".to_owned());

    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("APP_URL", "https://short.example.test")
        .with_providers(move |providers| {
            providers.add(ShortUrlServiceProvider::new().config(config.clone()));
        })
        .with_services(|app| {
            let mut middleware = MiddlewareGroup::new();
            middleware.append(AuditRouteHeader);
            register_routes(app, Some("/go"), middleware);
        })
        .create();
    app.command("migrate --force").await.assert_successful();

    let link = app
        .scope(|| async {
            let service = container::resolve::<ShortUrlService>().await?;
            Ok::<_, laravel::Error>(
                service
                    .builder()?
                    .destination_url("https://example.com/custom")
                    .url_key("route-test")
                    .make()
                    .await?,
            )
        })
        .await
        .expect("link creation succeeds");
    assert_eq!(link.default_short_url, "https://short.example.test/go/route-test");

    app.get("/short/route-test").await.assert_status(404);
    let response = app.get("/go/route-test").await;
    response.assert_status(301);
    response.assert_header("location", "https://example.com/custom");
    response.assert_header("x-short-url-route", "custom");
}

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

#[tokio::test]
async fn cookbook_custom_key_generator_and_user_agent_driver() {
    let inner = CsprngKeyGenerator::new(
        "AshAllenDesign\\ShortURL",
        6,
        "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890",
    )
    .expect("valid generator");
    let generator: Arc<dyn UrlKeyGenerator> = Arc::new(PrefixedGenerator { inner });
    let driver: Arc<dyn UserAgentDriver> = Arc::new(FixedUaDriver);

    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("APP_URL", "https://short.example.test")
        .with_providers(move |providers| {
            providers.add(
                ShortUrlServiceProvider::new()
                    .with_key_generator(Arc::clone(&generator))
                    .with_user_agent_driver(Arc::clone(&driver)),
            );
        })
        .create();
    app.command("migrate --force").await.assert_successful();

    let link = app
        .scope(|| async {
            let service = container::resolve::<ShortUrlService>().await?;
            Ok::<_, laravel::Error>(
                service
                    .builder()?
                    .destination_url("https://example.com/drivers")
                    .make()
                    .await?,
            )
        })
        .await
        .expect("custom generator link succeeds");
    assert!(link.url_key.starts_with("t_"));
    assert_eq!(link.url_key.len(), 8);

    app.get(format!("/short/{}", link.url_key))
        .await
        .assert_status(301);

    let visits = app
        .scope(|| async {
            let service = container::resolve::<ShortUrlService>().await?;
            Ok::<_, laravel::Error>(service.visits(&link).await?)
        })
        .await
        .expect("visits load");
    assert_eq!(visits.len(), 1);
    assert_eq!(visits[0].operating_system.as_deref(), Some("Linux"));
    assert_eq!(visits[0].browser.as_deref(), Some("CustomClient"));
    assert_eq!(visits[0].device_type, Some(DeviceType::Desktop));
}

#[test]
fn cookbook_core_crate_validation_and_query_forwarding() {
    let destination = validate_destination_url(
        "http://example.com/docs#intro",
        &["http://".into(), "https://".into()],
        true,
    )
    .expect("valid destination");
    assert_eq!(destination, "https://example.com/docs#intro");

    let generator = CsprngKeyGenerator::new(
        "AshAllenDesign\\ShortURL",
        6,
        "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890",
    )
    .expect("valid generator");
    let existing: HashSet<String> = HashSet::new();
    let key = generate_unique_key(&generator, 16, |candidate| Ok(existing.contains(candidate)))
        .expect("unique key");
    assert_eq!(key.len(), 6);

    let target = forward_query_params(&destination, Some("ref=docs&lang=en")).expect("forwarded query");
    assert_eq!(target, "https://example.com/docs?ref=docs&lang=en#intro");
}
