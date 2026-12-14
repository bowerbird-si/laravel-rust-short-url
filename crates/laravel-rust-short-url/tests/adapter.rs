//! SQLite integration tests for the service provider, storage, and redirect handler.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::config::database::{ConnectionConfig, Database, SqliteOptions};
use laravel::db::{self, Row, col, values};
use laravel::http::{Middleware, MiddlewareGroup, Next, Request, Response};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests, TestRequest};
use laravel_rust_short_url::{
    DeviceType, ParsedUserAgent, ShortUrlConfig, ShortUrlError, ShortUrlResolver, ShortUrlServiceProvider,
    ShortUrlSettings, ShortUrlStore, Timestamp, UrlKeyGenerator, UserAgentDriver, VisitRequest,
    handle_redirect, migrations, register_routes,
};

use support::{Visits, app_builder, migrate, service};

const DESTINATION: &str = "https://example.com/guide";
const CLIENT_IP: [u8; 4] = [192, 0, 2, 10];

fn get(app: &laravel::Application, path: impl AsRef<str>) -> TestRequest {
    app.get(path).with_ip(CLIENT_IP)
}

#[tokio::test]
async fn named_and_default_connections() -> laravel::Result<()> {
    let events = Visits::default();
    let app = events
        .register(app_builder(ShortUrlServiceProvider::new()))
        .with_env("SHORT_URL_CONNECTION", "links")
        .with_config(|config, _| {
            config
                .section_mut::<Database>()
                .add_connection("links", ConnectionConfig::sqlite(SqliteOptions::new()));
        })
        .create();
    migrate(&app).await;
    app.command("migrate --database=links --force")
        .await
        .assert_successful();

    let link = app
        .scope(async || -> laravel::Result<_> {
            let service = service().await?;
            let link = service
                .builder()?
                .destination_url(DESTINATION)
                .url_key("named")
                .make()
                .await?;
            assert_eq!(service.find_by_key("named").await?, Some(link.clone()));
            let fallback = ShortUrlStore::new(&ShortUrlConfig::default());
            assert_eq!(fallback.find_by_key("named").await?, None);
            let mut defaults = ShortUrlConfig::default();
            defaults.connection = Some(String::new());
            let builder =
                laravel_rust_short_url::ShortUrlBuilder::new(defaults.clone(), "https://short.example.test")?;
            let fallback = ShortUrlStore::new(&defaults);
            fallback
                .create(builder.destination_url(DESTINATION).url_key("default"))
                .await?;
            assert!(fallback.find_by_key("default").await?.is_some());
            assert!(service.find_by_key("default").await?.is_none());
            Ok(link)
        })
        .await?;
    get(&app, "/short/named").await.assert_status(301);
    let visits = app
        .scope(async || service().await?.visits(&link).await.map_err(laravel::Error::from))
        .await?;
    assert_eq!(visits.len(), 1);
    assert_eq!(events.recorded().len(), 1);
    Ok(())
}

struct MarkRedirect;

impl Middleware for MarkRedirect {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        Ok(next
            .run(request)
            .await
            .with_header("x-short-url-test", "middleware ran"))
    }
}

#[tokio::test]
async fn route_middleware_runs() -> laravel::Result<()> {
    let app = app_builder(ShortUrlServiceProvider::new().with_middleware(MarkRedirect)).create();
    migrate(&app).await;
    app.scope(async || -> laravel::Result<_> {
        let service = service().await?;
        assert_eq!(service.middleware(), [std::any::type_name::<MarkRedirect>()]);
        let builder = service.builder()?.destination_url(DESTINATION).url_key("marked");
        assert_eq!(builder.middleware(), service.middleware());
        assert_eq!(builder.to_attributes()?.url_key, "marked");
        Ok(builder.make().await?)
    })
    .await?;
    get(&app, "/short/marked")
        .await
        .assert_status(301)
        .assert_header("x-short-url-test", "middleware ran");
    Ok(())
}

#[tokio::test]
async fn unattached_middleware_names_fail_boot() {
    for validate_config in [false, true] {
        let mut config = ShortUrlConfig::default();
        config.middleware = vec!["throttle".into()];
        config.validate_config = validate_config;
        let app = app_builder(ShortUrlServiceProvider::new().config(config)).create();
        let error = app
            .boot()
            .await
            .err()
            .unwrap_or_else(|| panic!("boot accepted a string middleware name"));
        assert!(matches!(
            error.downcast_ref::<ShortUrlError>(),
            Some(ShortUrlError::ConfigValidation { field, message })
                if field == "middleware" && message.contains("ShortUrlServiceProvider::with_middleware")
        ));
    }
}

#[tokio::test]
async fn redirect_handler_404s_are_not_cached() -> laravel::Result<()> {
    let app = app_builder(ShortUrlServiceProvider::new())
        .with_services(|app| {
            app.routing().routes(|route| {
                route.get("/missing-parameter", handle_redirect);
            });
        })
        .create();
    migrate(&app).await;
    for path in ["/missing-parameter", "/short/unknown"] {
        get(&app, path)
            .await
            .assert_not_found()
            .assert_header("cache-control", "private, no-store");
    }
    Ok(())
}

#[tokio::test]
async fn default_route_can_be_disabled_and_manually_mounted() -> laravel::Result<()> {
    let app = app_builder(ShortUrlServiceProvider::new())
        .with_env("SHORT_URL_DISABLE_DEFAULT_ROUTE", "true")
        .with_services(|app| register_routes(app, Some("/custom"), MiddlewareGroup::new()))
        .create();
    migrate(&app).await;
    app.scope(async || -> laravel::Result<_> {
        Ok(service()
            .await?
            .builder()?
            .destination_url(DESTINATION)
            .url_key("manual")
            .make()
            .await?)
    })
    .await?;
    get(&app, "/short/manual").await.assert_not_found();
    get(&app, "/custom/manual")
        .await
        .assert_status(301)
        .assert_header("location", DESTINATION);
    Ok(())
}

#[tokio::test]
async fn boot_validates_only_when_enabled() -> laravel::Result<()> {
    let invalid = app_builder(ShortUrlServiceProvider::new())
        .with_env("SHORT_URL_VALIDATE_CONFIG", "true")
        .with_env("SHORT_URL_KEY_LENGTH", "2")
        .create();
    let error = invalid
        .boot()
        .await
        .err()
        .unwrap_or_else(|| panic!("Invalid key length passed boot"));
    assert!(error.to_string().contains("key_length"), "{error}");

    app_builder(ShortUrlServiceProvider::new())
        .with_env("SHORT_URL_VALIDATE_CONFIG", "false")
        .with_env("SHORT_URL_KEY_LENGTH", "2")
        .create()
        .boot()
        .await?;

    app_builder(ShortUrlServiceProvider::new())
        .with_env("SHORT_URL_VALIDATE_CONFIG", "true")
        .create()
        .boot()
        .await
}

struct SyntheticUserAgent;

impl UserAgentDriver for SyntheticUserAgent {
    fn parse(&self, user_agent: Option<&str>) -> ParsedUserAgent {
        assert_eq!(user_agent, Some("Example/1.0"));
        let mut parsed = ParsedUserAgent::default();
        parsed.browser = Some("Example".into());
        parsed.device_type = Some(DeviceType::Tablet);
        parsed
    }
}

#[tokio::test]
async fn injected_user_agent_driver() -> laravel::Result<()> {
    let app =
        app_builder(ShortUrlServiceProvider::new().with_user_agent_driver(Arc::new(SyntheticUserAgent)))
            .create();
    migrate(&app).await;
    let link = app
        .scope(async || -> laravel::Result<_> {
            Ok(service()
                .await?
                .builder()?
                .destination_url(DESTINATION)
                .url_key("driver")
                .make()
                .await?)
        })
        .await?;
    get(&app, "/short/driver")
        .header("user-agent", "Example/1.0")
        .await
        .assert_status(301);
    app.scope(async || -> laravel::Result<()> {
        let visits = service().await?.visits(&link).await?;
        assert_eq!(visits.len(), 1);
        assert_eq!(visits[0].browser.as_deref(), Some("Example"));
        assert_eq!(visits[0].device_type, Some(DeviceType::Tablet));
        Ok(())
    })
    .await
}

#[derive(Default)]
struct CollisionKeys(AtomicUsize);

impl UrlKeyGenerator for CollisionKeys {
    fn generate_random(&self) -> Result<String, ShortUrlError> {
        Ok(match self.0.fetch_add(1, Ordering::SeqCst) {
            0 => "present",
            1 => "race",
            _ => "available",
        }
        .into())
    }

    fn generate_key_using(&self, seed: Option<u64>) -> Result<String, ShortUrlError> {
        seed.map_or_else(|| self.generate_random(), |seed| Ok(format!("fixed{seed}")))
    }
}

#[tokio::test]
async fn generator_retries_precheck_and_insert_conflicts() -> laravel::Result<()> {
    let generator = Arc::new(CollisionKeys::default());
    let mut config = ShortUrlConfig::default();
    config.max_key_generation_attempts = 3;
    let app = app_builder(
        ShortUrlServiceProvider::new()
            .config(config)
            .with_key_generator(generator.clone()),
    )
    .create();
    migrate(&app).await;
    app.scope(async || -> laravel::Result<()> {
        let service = service().await?;
        service
            .builder()?
            .destination_url(DESTINATION)
            .url_key("present")
            .make()
            .await?;
        // Simulate a competing insert between the availability query and constraint check.
        // The trigger's insert rolls back with the failed statement.
        db::default_connection()?
            .query(
                "CREATE TRIGGER simulate_conflict BEFORE INSERT ON short_urls
             WHEN NEW.url_key = 'race' AND NEW.destination_url <> 'https://example.com/fixture'
             BEGIN
               INSERT INTO short_urls (destination_url, default_short_url, url_key)
               VALUES ('https://example.com/fixture', NEW.default_short_url, NEW.url_key);
             END",
            )
            .statement()
            .await?;

        let link = service.builder()?.destination_url(DESTINATION).make().await?;
        assert_eq!(link.url_key, "available");
        assert_eq!(generator.0.load(Ordering::SeqCst), 3);
        assert!(service.find_by_key("race").await?.is_none());
        assert!(matches!(
            service.builder()?.destination_url(DESTINATION).url_key("race").make().await,
            Err(ShortUrlError::DuplicateUrlKey { key }) if key == "race"
        ));

        let seeded = || -> Result<_, ShortUrlError> {
            Ok(service
                .builder()?
                .destination_url(DESTINATION)
                .generate_key_using(42))
        };
        assert_eq!(seeded()?.make().await?.url_key, "fixed42");
        assert!(matches!(
            seeded()?.make().await,
            Err(ShortUrlError::DuplicateUrlKey { key }) if key == "fixed42"
        ));
        assert!(matches!(
            service.builder()?.destination_url(DESTINATION).make().await,
            Err(ShortUrlError::KeyGenerationExhausted { attempts: 3 })
        ));
        assert_eq!(generator.0.load(Ordering::SeqCst), 6);
        Ok(())
    })
    .await
}

#[tokio::test]
async fn prefixes_mount_the_laravel_route() -> laravel::Result<()> {
    for (prefix, path) in [
        (None, "/short"),
        (Some("/s/"), "/s"),
        (Some("/"), ""),
        (Some("none"), ""),
    ] {
        let mut builder = app_builder(ShortUrlServiceProvider::new());
        if let Some(prefix) = prefix {
            builder = builder.with_env("SHORT_URL_PREFIX", prefix);
        }
        let app = builder.create();
        migrate(&app).await;
        app.scope(async || -> laravel::Result<()> {
            let service = service().await?;
            assert_eq!(
                service.prefix().as_deref(),
                (!path.is_empty()).then(|| path.trim_matches('/'))
            );
            let link = service
                .builder()?
                .destination_url(DESTINATION)
                .url_key("prefix")
                .make()
                .await?;
            assert_eq!(
                link.default_short_url,
                format!("https://short.example.test{path}/prefix")
            );
            let route = laravel::url::route(handle_redirect, "prefix")?;
            assert_eq!(route, link.default_short_url);
            Ok(())
        })
        .await?;
        get(&app, format!("{path}/prefix")).await.assert_status(301);
    }

    for prefix in [None, Some(String::new())] {
        let mut settings = ShortUrlConfig::default();
        settings.prefix = prefix;
        let app = app_builder(ShortUrlServiceProvider::new().config(settings)).create();
        app.boot().await?;
        let routes: Vec<_> = app.routes().handled_by(handle_redirect).collect();
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].uri, "/{shortURLKey}");
    }
    Ok(())
}

#[tokio::test]
async fn model_queries_and_cascade() -> laravel::Result<()> {
    let app = app_builder(ShortUrlServiceProvider::new()).create();
    migrate(&app).await;
    let (link, other) = app
        .scope(async || -> laravel::Result<_> {
            let service = service().await?;
            let link = service
                .builder()?
                .destination_url(DESTINATION)
                .url_key("find+ me")
                .make()
                .await?;
            let other = service
                .builder()?
                .destination_url(DESTINATION)
                .url_key("Find+ me")
                .make()
                .await?;
            assert_eq!(link.url_key, "find%2B+me");
            assert_eq!(service.find_by_key("find%2B+me").await?, Some(link.clone()));
            assert_eq!(service.find_by_key("FIND%2B+me").await?, None);
            assert_eq!(
                service.find_by_destination_url(DESTINATION).await?,
                [link.clone(), other.clone()]
            );
            Ok((link, other))
        })
        .await?;
    get(&app, "/short/find%2B+me").await.assert_status(301);
    app.scope(async || -> laravel::Result<()> {
        let service = service().await?;
        let visits = service.visits(&link).await?;
        assert_eq!(visits.len(), 1);
        assert_eq!(service.short_url(&visits[0]).await?, Some(link.clone()));
        assert!(service.visits(&other).await?.is_empty());
        db::table("short_urls")
            .filter(col("id").eq(link.id))
            .delete()
            .await?;
        assert!(service.visits(&link).await?.is_empty());
        assert_eq!(service.short_url(&visits[0]).await?, None);
        assert_eq!(service.find_by_destination_url(DESTINATION).await?, [other]);
        Ok(())
    })
    .await
}

#[tokio::test]
async fn migrations_register_and_enforce_schema() -> laravel::Result<()> {
    let app = app_builder(ShortUrlServiceProvider::new().without_migrations())
        .with_migrations(migrations())
        .create();
    migrate(&app).await;
    app.scope(async || -> laravel::Result<()> {
        let connection = db::default_connection()?;
        assert!(connection.schema().has_table("short_urls").await?);
        assert!(connection.schema().has_table("short_url_visits").await?);
        let links = connection.query("PRAGMA table_info(short_urls)").select().await?;
        let visits = connection
            .query("PRAGMA table_info(short_url_visits)")
            .select()
            .await?;
        let columns = |rows: Vec<Row>| -> laravel::Result<Vec<(String, String, Option<String>)>> {
            rows.into_iter()
                .map(|row| {
                    Ok((
                        row.try_get("name")?,
                        row.try_get("type")?,
                        row.try_get("dflt_value")?,
                    ))
                })
                .collect()
        };
        let expected = |columns: &[(&str, &str, Option<&str>)]| -> Vec<_> {
            columns
                .iter()
                .map(|(name, ty, default)| (name.to_string(), (*ty).to_string(), default.map(str::to_owned)))
                .collect()
        };
        let redeemed = &links[17];
        assert_eq!(redeemed.try_get::<String>("name")?, "redeemed_at");
        assert_eq!(redeemed.try_get::<i64>("notnull")?, 0);
        assert_eq!(
            columns(links)?,
            expected(&[
                ("id", "INTEGER", None),
                ("destination_url", "TEXT", None),
                ("url_key", "varchar", None),
                ("default_short_url", "TEXT", None),
                ("single_use", "tinyint(1)", Some("0")),
                ("forward_query_params", "tinyint(1)", Some("0")),
                ("track_visits", "tinyint(1)", Some("1")),
                ("redirect_status_code", "INTEGER", Some("301")),
                ("track_ip_address", "tinyint(1)", Some("0")),
                ("track_operating_system", "tinyint(1)", Some("0")),
                ("track_operating_system_version", "tinyint(1)", Some("0")),
                ("track_browser", "tinyint(1)", Some("0")),
                ("track_browser_version", "tinyint(1)", Some("0")),
                ("track_referer_url", "tinyint(1)", Some("0")),
                ("track_device_type", "tinyint(1)", Some("0")),
                ("activated_at", "datetime", None),
                ("deactivated_at", "datetime", None),
                ("redeemed_at", "datetime", None),
                ("created_at", "datetime", None),
                ("updated_at", "datetime", None),
            ])
        );
        assert_eq!(
            columns(visits)?,
            expected(&[
                ("id", "INTEGER", None),
                ("short_url_id", "INTEGER", None),
                ("ip_address", "varchar", None),
                ("operating_system", "varchar", None),
                ("operating_system_version", "varchar", None),
                ("browser", "varchar", None),
                ("browser_version", "varchar", None),
                ("device_type", "varchar", None),
                ("referer_url", "TEXT", None),
                ("visited_at", "datetime", None),
                ("created_at", "datetime", None),
                ("updated_at", "datetime", None),
            ])
        );
        let foreign_keys = connection
            .query("PRAGMA foreign_key_list(short_url_visits)")
            .select()
            .await?;
        assert_eq!(foreign_keys.len(), 1);
        let foreign_key = &foreign_keys[0];
        assert_eq!(foreign_key.try_get::<String>("table")?, "short_urls");
        assert_eq!(foreign_key.try_get::<String>("from")?, "short_url_id");
        assert_eq!(foreign_key.try_get::<String>("to")?, "id");
        assert_eq!(foreign_key.try_get::<String>("on_delete")?, "CASCADE");
        let values = values! {
            "url_key": "unique",
            "destination_url": DESTINATION,
            "default_short_url": "https://short.example.test/short/unique",
        };
        db::table("short_urls").insert(values.clone()).await?;
        let duplicate = db::table("short_urls").insert(values).await;
        assert!(duplicate.is_err_and(|error| db::is_unique_violation(&error)));
        let orphan = db::table("short_url_visits")
            .insert(values! {
                "short_url_id": 123456,
                "visited_at": laravel::now().timestamp(),
            })
            .await;
        assert!(orphan.is_err_and(|error| db::is_foreign_key_violation(&error)));
        Ok(())
    })
    .await?;

    let app = app_builder(ShortUrlServiceProvider::new())
        .with_env("SHORT_URL_MIGRATIONS", "false")
        .create();
    migrate(&app).await;
    app.scope(async || -> laravel::Result<()> {
        assert!(!db::default_connection()?.schema().has_table("short_urls").await?);
        Ok(())
    })
    .await
}

#[test]
fn device_type_constants_match_php() -> laravel::Result<()> {
    use laravel_rust_short_url_core::user_agent::{
        DEVICE_TYPE_DESKTOP, DEVICE_TYPE_MOBILE, DEVICE_TYPE_ROBOT, DEVICE_TYPE_TABLET,
    };

    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../conformance/fixtures/resolver-and-redirect.json"
    ))?;
    for (name, constant, device) in [
        ("mobile", DEVICE_TYPE_MOBILE, DeviceType::Mobile),
        ("desktop", DEVICE_TYPE_DESKTOP, DeviceType::Desktop),
        ("tablet", DEVICE_TYPE_TABLET, DeviceType::Tablet),
        ("robot", DEVICE_TYPE_ROBOT, DeviceType::Robot),
    ] {
        assert_eq!(fixture["device_type_constants"][name].as_str(), Some(constant));
        assert_eq!(device.as_str(), constant);
        assert_eq!(constant.parse::<DeviceType>()?, device);
    }
    Ok(())
}

#[tokio::test]
async fn provider_registers_services_routes_and_migrations() -> laravel::Result<()> {
    let app = app_builder(ShortUrlServiceProvider::new()).create();
    migrate(&app).await;
    assert!(app.config().section::<ShortUrlSettings>().migrations);
    assert_eq!(app.routes().handled_by(handle_redirect).count(), 1);
    app.scope(async || -> laravel::Result<()> {
        laravel::resolve::<ShortUrlStore>().await?;
        laravel::resolve::<ShortUrlResolver>().await?;
        laravel::resolve::<dyn UrlKeyGenerator>().await?;
        laravel::resolve::<dyn UserAgentDriver>().await?;
        let link = service()
            .await?
            .builder()?
            .destination_url(DESTINATION)
            .make()
            .await?;
        assert_eq!(link.url_key.len(), ShortUrlConfig::default().key_length);
        Ok(())
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_single_use_redemption() -> laravel::Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("redeem.sqlite");
    let events = Visits::default();
    let app = events
        .register(app_builder(ShortUrlServiceProvider::new()))
        .with_config(move |config, _| {
            let database = config.section_mut::<Database>();
            let connection =
                ConnectionConfig::sqlite(SqliteOptions::new().filename(&path).create_if_missing(true))
                    .max_connections(4);
            database.add_connection(database.default.clone(), connection);
        })
        .create();
    migrate(&app).await;
    let link = app
        .scope(async || -> laravel::Result<_> {
            Ok(service()
                .await?
                .builder()?
                .destination_url(DESTINATION)
                .url_key("once")
                .single_use(true)
                .track_visits(false)
                .make()
                .await?)
        })
        .await?;

    app.request(laravel::http::Method::HEAD, "/short/once")
        .with_ip(CLIENT_IP)
        .await
        .assert_status(405);
    let (a, b, c) = tokio::join!(
        get(&app, "/short/once"),
        get(&app, "/short/once"),
        get(&app, "/short/once")
    );
    let mut codes = [a.status().as_u16(), b.status().as_u16(), c.status().as_u16()];
    codes.sort_unstable();
    assert_eq!(codes, [301, 404, 404]);
    for response in [a, b, c] {
        response.assert_header("cache-control", "private, no-store");
    }
    app.scope(async || -> laravel::Result<()> {
        let visits = service().await?.visits(&link).await?;
        assert_eq!(visits.len(), 1);
        assert_eq!(visits[0].ip_address, None);
        Ok(())
    })
    .await?;
    assert_eq!(events.recorded().len(), 1);
    Ok(())
}

#[tokio::test]
async fn event_is_deferred_to_outer_commit_and_dropped_on_rollback() -> laravel::Result<()> {
    let events = Visits::default();
    let app = events
        .register(app_builder(ShortUrlServiceProvider::new()))
        .create();
    migrate(&app).await;
    app.scope(async || -> laravel::Result<()> {
        let service = service().await?;
        let link = service
            .builder()?
            .destination_url(DESTINATION)
            .url_key("outer")
            .single_use(true)
            .make()
            .await?;
        let resolver = laravel::resolve::<ShortUrlResolver>().await?;
        let mut tx = db::begin().await?;
        tx.scope(async |_| -> laravel::Result<()> {
            resolver.handle_visit("outer", &VisitRequest::default()).await?;
            assert!(events.recorded().is_empty());
            Ok(())
        })
        .await?;
        tx.rollback().await?;
        assert!(events.recorded().is_empty());
        assert!(service.visits(&link).await?.is_empty());
        assert_eq!(service.find_by_key("outer").await?, Some(link.clone()));

        let mut tx = db::begin().await?;
        tx.scope(async |_| -> laravel::Result<()> {
            resolver.handle_visit("outer", &VisitRequest::default()).await?;
            assert!(events.recorded().is_empty());
            Ok(())
        })
        .await?;
        tx.commit().await?;
        assert_eq!(events.recorded().len(), 1);
        Ok(())
    })
    .await
}

#[tokio::test]
async fn rejects_tampered_destination_without_visit_or_event() -> laravel::Result<()> {
    let events = Visits::default();
    let app = events
        .register(app_builder(ShortUrlServiceProvider::new()))
        .create();
    migrate(&app).await;
    let link = app
        .scope(async || -> laravel::Result<_> {
            let link = service()
                .await?
                .builder()?
                .destination_url(DESTINATION)
                .url_key("tampered")
                .forward_query_params(true)
                .make()
                .await?;
            db::table("short_urls")
                .filter(col("id").eq(link.id))
                .update(values! { "destination_url": "javascript:alert(1)" })
                .await?;
            Ok(link)
        })
        .await?;
    get(&app, "/short/tampered?ref=example")
        .await
        .assert_not_found()
        .assert_header_missing("location");
    app.scope(async || -> laravel::Result<()> {
        assert!(service().await?.visits(&link).await?.is_empty());
        Ok(())
    })
    .await?;
    app.scope(async || -> laravel::Result<()> {
        db::table("short_urls")
            .filter(col("id").eq(link.id))
            .update(values! {
                "destination_url": DESTINATION,
                "redirect_status_code": 304,
            })
            .await?;
        Ok(())
    })
    .await?;
    get(&app, "/short/tampered")
        .await
        .assert_not_found()
        .assert_header("cache-control", "private, no-store")
        .assert_header_missing("location");
    app.scope(async || -> laravel::Result<()> {
        assert!(service().await?.visits(&link).await?.is_empty());
        Ok(())
    })
    .await?;
    assert!(events.recorded().is_empty());
    Ok(())
}

#[tokio::test]
async fn forwarded_query_preserves_target_components() -> laravel::Result<()> {
    let app = app_builder(ShortUrlServiceProvider::new()).create();
    migrate(&app).await;
    app.scope(async || -> laravel::Result<()> {
        service()
            .await?
            .builder()?
            .destination_url("https://example.com/guide?existing=1#section")
            .url_key("forward")
            .forward_query_params(true)
            .make()
            .await?;
        Ok(())
    })
    .await?;
    let response = get(&app, "/short/forward?next=//example.test/path&anchor=%23changed").await;
    response.assert_status(301).assert_header(
        "location",
        "https://example.com/guide?existing=1&next=%2F%2Fexample.test%2Fpath&anchor=%23changed#section",
    );
    Ok(())
}

#[tokio::test]
async fn ip_is_stored_only_when_both_tracking_flags_are_enabled() -> laravel::Result<()> {
    let app = app_builder(ShortUrlServiceProvider::new()).create();
    migrate(&app).await;
    for (key, address, track_visits, track_ip) in [
        ("v4", "192.0.2.10", true, true),
        ("v6", "2001:db8::1", true, true),
        ("noip", "192.0.2.10", true, false),
        ("notracking", "2001:db8::1", false, true),
    ] {
        let link = app
            .scope(async || -> laravel::Result<_> {
                Ok(service()
                    .await?
                    .builder()?
                    .destination_url(DESTINATION)
                    .url_key(key)
                    .track_visits(track_visits)
                    .track_ip_address(track_ip)
                    .make()
                    .await?)
            })
            .await?;
        get(&app, format!("/short/{key}"))
            .with_ip(address.parse::<IpAddr>()?)
            .await
            .assert_status(301);
        app.scope(async || -> laravel::Result<()> {
            let visits = service().await?.visits(&link).await?;
            assert_eq!(visits.len(), 1);
            assert_eq!(
                visits[0].ip_address.as_deref(),
                (track_visits && track_ip).then_some(address),
                "{key}"
            );
            Ok(())
        })
        .await?;
    }
    Ok(())
}

#[tokio::test]
async fn deleting_visit_history_does_not_reopen_single_use_link() -> laravel::Result<()> {
    let events = Visits::default();
    let app = events
        .register(app_builder(ShortUrlServiceProvider::new()))
        .create();
    migrate(&app).await;
    app.scope(async || -> laravel::Result<()> {
        service()
            .await?
            .builder()?
            .destination_url(DESTINATION)
            .url_key("durable")
            .single_use(true)
            .redirect_status_code(302)
            .make()
            .await?;
        Ok(())
    })
    .await?;

    get(&app, "/short/durable").await.assert_status(302);
    let [event] = events
        .recorded()
        .try_into()
        .unwrap_or_else(|_| panic!("Expected one visit event"));
    assert_eq!(
        event.short_url.redeemed_at,
        Some(event.short_url_visit.visited_at)
    );
    app.scope(async || -> laravel::Result<()> {
        assert_eq!(
            service().await?.find_by_key("durable").await?,
            Some(event.short_url)
        );
        assert_eq!(db::table("short_url_visits").delete().await?, 1);
        Ok(())
    })
    .await?;

    get(&app, "/short/durable")
        .await
        .assert_not_found()
        .assert_header("cache-control", "private, no-store");
    app.scope(async || -> laravel::Result<()> {
        let resolver = laravel::resolve::<ShortUrlResolver>().await?;
        assert!(matches!(
            resolver.handle_visit("durable", &VisitRequest::default()).await,
            Err(ShortUrlError::SingleUseExhausted)
        ));
        assert_eq!(db::table("short_url_visits").count().await?, 0);
        Ok(())
    })
    .await?;
    assert_eq!(events.recorded().len(), 1);
    Ok(())
}

#[tokio::test]
async fn activation_is_checked_with_the_clock_sampled_after_the_lock() -> laravel::Result<()> {
    let events = Visits::default();
    let app = Arc::new(
        events
            .register(app_builder(ShortUrlServiceProvider::new()))
            .create(),
    );
    let before = Timestamp::from_second(60)?;
    let activation = Timestamp::from_second(120)?;
    app.travel_to(before);
    migrate(&app).await;
    app.scope(async || -> laravel::Result<()> {
        let service = service().await?;
        let link = service
            .builder()?
            .destination_url(DESTINATION)
            .url_key("future")
            .single_use(true)
            .activate_at(activation)
            .make()
            .await?;
        let resolver = laravel::resolve::<ShortUrlResolver>().await?;
        assert!(matches!(
            resolver
                .handle_visit_at("future", &VisitRequest::default(), before)
                .await,
            Err(ShortUrlError::NotYetActive)
        ));
        assert_eq!(service.find_by_key("future").await?, Some(link.clone()));
        assert!(service.visits(&link).await?.is_empty());
        assert!(events.recorded().is_empty());

        // Advance time when the writer-lock statement completes inside the visit transaction.
        let weak_app = Arc::downgrade(&app);
        db::listen(move |query| {
            if query
                .sql
                .starts_with("update `short_urls` set `updated_at` = `updated_at`")
                && let Some(app) = weak_app.upgrade()
            {
                app.travel_to(activation);
            }
        });
        let (redeemed, visit, _) = resolver.handle_visit("future", &VisitRequest::default()).await?;
        assert_eq!(redeemed.redeemed_at, Some(activation));
        assert_eq!(visit.visited_at, activation);
        Ok(())
    })
    .await?;
    get(&app, "/short/future").await.assert_not_found();
    assert_eq!(events.recorded().len(), 1);
    Ok(())
}

#[tokio::test]
async fn legacy_visit_blocks_a_single_use_claim() -> laravel::Result<()> {
    let events = Visits::default();
    let app = events
        .register(app_builder(ShortUrlServiceProvider::new()))
        .create();
    migrate(&app).await;
    app.scope(async || -> laravel::Result<()> {
        let service = service().await?;
        let link = service
            .builder()?
            .destination_url(DESTINATION)
            .url_key("legacy")
            .single_use(true)
            .make()
            .await?;
        let visited_at =
            laravel_rust_short_url::Timestamp::from_second(laravel::now().timestamp().as_second())?;
        db::table("short_url_visits")
            .insert(values! { "short_url_id": link.id, "visited_at": visited_at })
            .await?;
        let resolver = laravel::resolve::<ShortUrlResolver>().await?;
        assert!(matches!(
            resolver.handle_visit("legacy", &VisitRequest::default()).await,
            Err(ShortUrlError::SingleUseExhausted)
        ));
        let healed = service
            .find_by_key("legacy")
            .await?
            .ok_or_else(|| laravel::Error::msg("missing link"))?;
        assert_eq!(healed.redeemed_at, Some(visited_at));
        assert_eq!(service.visits(&link).await?.len(), 1);
        // Deleting visit history afterwards still keeps the single-use link exhausted.
        db::table("short_url_visits").delete().await?;
        assert!(matches!(
            resolver.handle_visit("legacy", &VisitRequest::default()).await,
            Err(ShortUrlError::SingleUseExhausted)
        ));
        Ok(())
    })
    .await?;
    assert!(events.recorded().is_empty());
    Ok(())
}

#[tokio::test]
async fn backfill_redeemed_at_preserves_exhaustion_after_visit_deletion() -> laravel::Result<()> {
    let events = Visits::default();
    let app = events
        .register(app_builder(ShortUrlServiceProvider::new()))
        .create();
    migrate(&app).await;
    let visited_at = app
        .scope(async || -> laravel::Result<_> {
            let service = service().await?;
            let link = service
                .builder()?
                .destination_url(DESTINATION)
                .url_key("imported-single")
                .single_use(true)
                .make()
                .await?;
            let visited_at =
                laravel_rust_short_url::Timestamp::from_second(laravel::now().timestamp().as_second())?;
            db::table("short_url_visits")
                .insert(values! { "short_url_id": link.id, "visited_at": visited_at })
                .await?;
            // Backfill durable redeemed_at before retention cleanup removes visit history.
            let updated = service.backfill_redeemed_at().await?;
            assert_eq!(updated, 1);
            let stored = service
                .find_by_key("imported-single")
                .await?
                .ok_or_else(|| laravel::Error::msg("missing link"))?;
            assert_eq!(stored.redeemed_at, Some(visited_at));
            db::table("short_url_visits").delete().await?;
            assert!(service.visits(&link).await?.is_empty());
            Ok(visited_at)
        })
        .await?;
    assert!(visited_at.as_second() > 0);
    let response = get(&app, "/short/imported-single").await;
    response.assert_status(404);
    response.assert_header("cache-control", "private, no-store");
    assert!(events.recorded().is_empty());
    Ok(())
}

#[tokio::test]
async fn maximum_length_reusable_key_redirects_without_updating_the_link() -> laravel::Result<()> {
    let app = app_builder(ShortUrlServiceProvider::new()).create();
    migrate(&app).await;
    let key = "a".repeat(255);
    let link = app.scope(async || -> laravel::Result<_> {
        db::default_connection()?
            .query("CREATE TRIGGER reject_update BEFORE UPDATE ON short_urls BEGIN SELECT RAISE(ABORT, 'unexpected link update'); END")
            .statement()
            .await?;
        Ok(service().await?.builder()?.destination_url(DESTINATION).url_key(&key).make().await?)
    }).await?;
    assert_eq!(
        link.default_short_url,
        format!("https://short.example.test/short/{key}")
    );
    for _ in 0..2 {
        get(&app, format!("/short/{key}"))
            .await
            .assert_status(301)
            .assert_header("location", DESTINATION);
    }
    app.scope(async || -> laravel::Result<()> {
        assert_eq!(service().await?.visits(&link).await?.len(), 2);
        Ok(())
    })
    .await
}

struct LongUserAgentFields;

impl UserAgentDriver for LongUserAgentFields {
    fn parse(&self, user_agent: Option<&str>) -> ParsedUserAgent {
        let field = user_agent.map(str::to_owned);
        let mut parsed = ParsedUserAgent::default();
        parsed.operating_system = field.clone();
        parsed.operating_system_version = field.clone();
        parsed.browser = field.clone();
        parsed.browser_version = field;
        parsed
    }
}

#[tokio::test]
async fn visit_field_boundaries_do_not_interrupt_redirects() -> laravel::Result<()> {
    for custom in [false, true] {
        let mut provider = ShortUrlServiceProvider::new();
        if custom {
            provider = provider.with_user_agent_driver(Arc::new(LongUserAgentFields));
        }
        let app = app_builder(provider).create();
        migrate(&app).await;
        let link = app
            .scope(async || -> laravel::Result<_> {
                Ok(service()
                    .await?
                    .builder()?
                    .destination_url(DESTINATION)
                    .url_key("bounded")
                    .make()
                    .await?)
            })
            .await?;
        for size in [255, 256] {
            let version = "1".repeat(size);
            let user_agent = if custom {
                version
            } else {
                format!("Mozilla/5.0 (Android {version}) Chrome/{version}")
            };
            get(&app, "/short/bounded")
                .header("user-agent", user_agent.as_str())
                .await
                .assert_status(301);
            if custom {
                // A direct resolver caller can supply a string longer than a parsed HTTP IP.
                app.scope(async || -> laravel::Result<()> {
                    let mut request = VisitRequest::default();
                    let ip_prefix = "192.0.2.1";
                    request.ip_address = Some(format!("{ip_prefix}{}", "1".repeat(size - ip_prefix.len())));
                    let resolver = laravel::resolve::<ShortUrlResolver>().await?;
                    let (_, visit, _) = resolver.handle_visit("bounded", &request).await?;
                    assert_eq!(
                        visit.ip_address.as_ref().map(String::len),
                        (size == 255).then_some(255)
                    );
                    Ok(())
                })
                .await?;
            }
        }
        app.scope(async || -> laravel::Result<()> {
            let visits = service().await?.visits(&link).await?;
            let http_visits: Vec<_> = visits
                .iter()
                .filter(|visit| visit.ip_address.as_deref() == Some("192.0.2.10"))
                .collect();
            assert_eq!(http_visits.len(), 2);
            for (index, visit) in http_visits.into_iter().enumerate() {
                let allowed = (index == 0).then_some(255);
                assert_eq!(visit.browser_version.as_ref().map(String::len), allowed);
                assert_eq!(visit.operating_system_version.as_ref().map(String::len), allowed);
                if custom {
                    assert_eq!(visit.browser.as_ref().map(String::len), allowed);
                    assert_eq!(visit.operating_system.as_ref().map(String::len), allowed);
                }
            }
            Ok(())
        })
        .await?;
    }
    Ok(())
}
