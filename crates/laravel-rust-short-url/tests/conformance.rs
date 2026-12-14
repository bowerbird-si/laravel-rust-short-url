//! PHP fixture replay through Laravel's SQLite store, HTTP routes, and event dispatcher.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::net::IpAddr;

use laravel::config::Env;
use laravel::db::{self, Values};
use laravel::testing::MakesHttpRequests;
use laravel_rust_short_url::{
    DeviceType, ShortUrl, ShortUrlConfig, ShortUrlError, ShortUrlMaker, ShortUrlServiceProvider,
    ShortUrlSettings, ShortUrlVisit,
};
use serde::Deserialize;
use serde_json::{Value, json};

use support::{Visits, app_builder, migrate, service};

const BUILDER: &str = include_str!("../../../conformance/fixtures/builder.json");
const REDIRECT: &str = include_str!("../../../conformance/fixtures/resolver-and-redirect.json");
const DEFAULTS: &str = include_str!("../../../conformance/fixtures/config-defaults.json");

fn require<T, E: std::fmt::Display>(result: Result<T, E>, case: &str) -> T {
    result.unwrap_or_else(|error| panic!("{case}: {error}"))
}

fn string<'a>(value: &'a Value, case: &str) -> &'a str {
    value.as_str().unwrap_or_else(|| panic!("{case}: missing string"))
}

#[derive(Deserialize)]
struct BuilderFixture {
    app_url: String,
    default_url: String,
    frozen_now: jiff::Timestamp,
    builder_cases: Vec<BuilderCase>,
}

#[derive(Deserialize)]
struct BuilderCase {
    id: String,
    input: BuilderInput,
    ok: bool,
    error: Option<String>,
    result: Value,
}

#[derive(Deserialize)]
struct BuilderInput {
    config: Value,
    destination_url: Option<String>,
    url_key: Option<String>,
    existing_url_key: Option<String>,
    generate_key_using: Option<u64>,
    redirect_status_code: Option<i32>,
    activate_at: Option<String>,
    deactivate_at: Option<String>,
    #[serde(flatten)]
    flags: Value,
}

impl BuilderInput {
    fn apply(&self, mut builder: ShortUrlMaker, case: &str) -> ShortUrlMaker {
        if let Some(value) = &self.destination_url {
            builder = builder.destination_url(value);
        }
        if let Some(value) = &self.url_key {
            builder = builder.url_key(value);
        }
        if let Some(value) = self.generate_key_using {
            builder = builder.generate_key_using(value);
        }
        if let Some(value) = self.redirect_status_code {
            builder = builder.redirect_status_code(value);
        }
        if let Some(value) = &self.activate_at {
            builder = builder.activate_at(require(value.parse(), case));
        }
        if let Some(value) = &self.deactivate_at {
            builder = builder.deactivate_at(require(value.parse(), case));
        }
        for (field, setter) in [
            (
                "secure",
                ShortUrlMaker::secure as fn(ShortUrlMaker, bool) -> ShortUrlMaker,
            ),
            ("single_use", ShortUrlMaker::single_use),
            ("forward_query_params", ShortUrlMaker::forward_query_params),
            ("track_visits", ShortUrlMaker::track_visits),
            ("track_ip_address", ShortUrlMaker::track_ip_address),
            ("track_operating_system", ShortUrlMaker::track_operating_system),
            (
                "track_operating_system_version",
                ShortUrlMaker::track_operating_system_version,
            ),
            ("track_browser", ShortUrlMaker::track_browser),
            ("track_browser_version", ShortUrlMaker::track_browser_version),
            ("track_referer_url", ShortUrlMaker::track_referer_url),
            ("track_device_type", ShortUrlMaker::track_device_type),
        ] {
            if let Some(value) = self.flags[field].as_bool() {
                builder = setter(builder, value);
            }
        }
        builder
    }
}

fn link_snapshot(link: &ShortUrl) -> Value {
    json!({
        "destination_url": link.destination_url,
        "default_short_url": link.default_short_url,
        "url_key": link.url_key,
        "single_use": link.single_use,
        "forward_query_params": link.forward_query_params,
        "track_visits": link.track_visits,
        "redirect_status_code": link.redirect_status_code,
        "track_ip_address": link.track_ip_address,
        "track_operating_system": link.track_operating_system,
        "track_operating_system_version": link.track_operating_system_version,
        "track_browser": link.track_browser,
        "track_browser_version": link.track_browser_version,
        "track_referer_url": link.track_referer_url,
        "track_device_type": link.track_device_type,
        "activated_at": link.activated_at.to_string(),
        "deactivated_at": link.deactivated_at.map(|stamp| stamp.to_string()),
        "tracking_enabled": link.tracking_enabled(),
        "tracking_fields": link.tracking_fields(),
    })
}

#[tokio::test]
async fn builder_cases_persist_through_laravel() {
    let fixture: BuilderFixture = require(serde_json::from_str(BUILDER), "builder fixtures");
    for case in fixture.builder_cases {
        let id = case.id.as_str();
        let input = &case.input;
        let mut config = ShortUrlConfig::default();
        config.default_url = input.config.get("default_url").map_or_else(
            || Some(fixture.default_url.clone()),
            |value| value.as_str().map(str::to_owned),
        );
        if let Some(prefix) = input.config.get("prefix") {
            config.prefix = prefix.as_str().map(str::to_owned);
        }
        if let Some(enforce) = input.config["enforce_https"].as_bool() {
            config.enforce_https = enforce;
        }
        if let Some(forward) = input.config["forward_query_params"].as_bool() {
            config.forward_query_params = forward;
        }
        let app = app_builder(ShortUrlServiceProvider::new().config(config))
            .with_env("APP_URL", &fixture.app_url)
            .create();
        app.travel_to(fixture.frozen_now);
        migrate(&app).await;
        app.scope(async || {
            let service = require(service().await, id);
            if let Some(key) = &input.existing_url_key {
                let duplicate = require(service.builder(), id)
                    .destination_url("https://example.com/fixture")
                    .url_key(key)
                    .make()
                    .await;
                require(duplicate, id);
            }
            let result = input.apply(require(service.builder(), id), id).make().await;
            assert_eq!(result.is_ok(), case.ok, "{id}: {result:?}");
            match result {
                Ok(link) => {
                    let stored = require(service.find_by_key(&link.url_key).await, id);
                    assert_eq!(stored.as_ref(), Some(&link), "{id}: stored link");
                    assert_eq!(link_snapshot(&link), case.result, "{id}");
                }
                Err(error) => {
                    assert!(case.error.is_some(), "{id}");
                    let expected = match id {
                        "builder-error-missing-destination" => ShortUrlError::MissingDestinationUrl,
                        "builder-error-disallowed-scheme" => ShortUrlError::DisallowedScheme {
                            scheme: "javascript".into(),
                        },
                        "builder-error-invalid-status-code-200" => {
                            ShortUrlError::InvalidRedirectStatusCode { code: 200 }
                        }
                        "builder-error-invalid-status-code-negative" => {
                            ShortUrlError::InvalidRedirectStatusCode { code: -100 }
                        }
                        "builder-error-activate-in-past" => ShortUrlError::ActivationInPast,
                        "builder-error-deactivate-in-past" => ShortUrlError::DeactivationInPast,
                        "builder-error-deactivate-before-activate" => {
                            ShortUrlError::DeactivationBeforeActivation
                        }
                        "builder-error-duplicate-url-key" => {
                            ShortUrlError::DuplicateUrlKey { key: "dupKey".into() }
                        }
                        _ => panic!("Unrecognized builder failure fixture {id}"),
                    };
                    assert_eq!(error, expected, "{id}");
                    let count = require(db::table("short_urls").count().await, id);
                    assert_eq!(count, u64::from(input.existing_url_key.is_some()), "{id}");
                }
            }
        })
        .await;
    }
}

#[derive(Deserialize)]
struct RedirectFixture {
    frozen_now: jiff::Timestamp,
    redirect_cases: Vec<RedirectCase>,
}

#[derive(Deserialize)]
struct RedirectCase {
    id: String,
    input: RedirectInput,
    responses: Vec<ExpectedResponse>,
    visit_count: usize,
    visits: Vec<Value>,
    events_dispatched: usize,
}

#[derive(Deserialize)]
struct RedirectInput {
    short_url: Option<serde_json::Map<String, Value>>,
    request: Request,
    #[serde(default)]
    repeat_request: bool,
}

#[derive(Deserialize)]
struct Request {
    path: String,
    ip: IpAddr,
    referer: Option<String>,
    user_agent: Option<String>,
}

#[derive(Deserialize)]
struct ExpectedResponse {
    status: u16,
    location: Option<String>,
}

fn visit_snapshot(visit: &ShortUrlVisit) -> Value {
    json!({
        "ip_address": visit.ip_address,
        "operating_system": visit.operating_system,
        "operating_system_version": visit.operating_system_version,
        "browser": visit.browser,
        "browser_version": visit.browser_version,
        "referer_url": visit.referer_url,
        "device_type": visit.device_type.map(DeviceType::as_str),
        "visited_at": visit.visited_at.to_string(),
    })
}

#[tokio::test]
async fn redirects_match_php_with_database_and_events() {
    let fixture: RedirectFixture = require(serde_json::from_str(REDIRECT), "redirect fixtures");
    for case in fixture.redirect_cases {
        let id = case.id.as_str();
        let events = Visits::default();
        let app = events
            .register(app_builder(ShortUrlServiceProvider::new()))
            .create();
        app.travel_to(fixture.frozen_now);
        migrate(&app).await;
        let link = app
            .scope(async || {
                let row = case.input.short_url.as_ref()?;
                // The PHP fixture generator sets the application's tracking defaults on each
                // record explicitly. The DDL deliberately defaults individual fields to false.
                let mut values = Values::new().set("activated_at", fixture.frozen_now);
                for field in [
                    "track_ip_address",
                    "track_operating_system",
                    "track_operating_system_version",
                    "track_browser",
                    "track_browser_version",
                    "track_referer_url",
                    "track_device_type",
                ] {
                    values = values.set(field, true);
                }
                for (field, value) in row {
                    values = match value {
                        Value::Bool(flag) => values.set(field, *flag),
                        Value::String(time)
                            if matches!(field.as_str(), "activated_at" | "deactivated_at") =>
                        {
                            values.set(field, require(time.parse::<jiff::Timestamp>(), id))
                        }
                        Value::String(text) => values.set(field, text.clone()),
                        Value::Number(number) => values.set(field, number.as_i64()),
                        _ => panic!("{id}: unexpected database value for {field}"),
                    };
                }
                let key = string(&row["url_key"], id);
                let values = values.set(
                    "default_short_url",
                    format!("https://short.example.test/short/{key}"),
                );
                require(db::table("short_urls").insert(values).await, id);
                let service = require(service().await, id);
                Some(
                    require(service.find_by_key(key).await, id)
                        .unwrap_or_else(|| panic!("{id}: missing seeded row")),
                )
            })
            .await;
        assert_eq!(
            case.responses.len(),
            1 + usize::from(case.input.repeat_request),
            "{id}"
        );
        for (index, expected) in case.responses.iter().enumerate() {
            let input = &case.input.request;
            let mut request = app.get(&input.path).with_ip(input.ip);
            if let Some(user_agent) = &input.user_agent {
                request = request.header("user-agent", user_agent);
            }
            if let Some(referer) = &input.referer {
                request = request.header("referer", referer);
            }
            let response = request.await;
            assert_eq!(
                response.status().as_u16(),
                expected.status,
                "{id}: response {index}"
            );
            assert_eq!(
                response.header("location"),
                expected.location.as_deref(),
                "{id}: response {index}"
            );
        }
        let visits = app
            .scope(async || {
                let count = require(db::table("short_url_visits").count().await, id);
                assert_eq!(count, case.visit_count as u64, "{id}");
                if let Some(link) = &link {
                    require(require(service().await, id).visits(link).await, id)
                } else {
                    Vec::new()
                }
            })
            .await;
        assert_eq!(
            visits.iter().map(visit_snapshot).collect::<Vec<_>>(),
            case.visits,
            "{id}"
        );
        let dispatched = events.recorded();
        assert_eq!(dispatched.len(), case.events_dispatched, "{id}");
        let mut expected_link = link;
        if let Some(link) = &mut expected_link
            && link.single_use
            && case.events_dispatched > 0
        {
            link.redeemed_at = Some(fixture.frozen_now);
        }
        for (event, visit) in dispatched.iter().zip(&visits) {
            assert_eq!(Some(&event.short_url), expected_link.as_ref(), "{id}");
            assert_eq!(&event.short_url_visit, visit, "{id}");
        }
    }
}

#[test]
fn config_defaults_from_laravel() {
    let settings = ShortUrlSettings::from_env(&Env::default());
    assert!(settings.migrations);
    let config = settings.to_core_config();
    let actual = json!({
        "prefix": config.prefix,
        "connection": config.connection,
        "middleware": config.middleware,
        "disable_default_route": config.disable_default_route,
        "default_url": config.default_url,
        "forward_query_params": config.forward_query_params,
        "enforce_https": config.enforce_https,
        "allowed_url_schemes": config.allowed_url_schemes,
        "key_length": config.key_length,
        "key_salt": config.key_salt,
        "alphabet": config.alphabet,
        "tracking.default_enabled": config.tracking.default_enabled,
        "tracking.fields.ip_address": config.tracking.fields.ip_address,
        "tracking.fields.operating_system": config.tracking.fields.operating_system,
        "tracking.fields.operating_system_version": config.tracking.fields.operating_system_version,
        "tracking.fields.browser": config.tracking.fields.browser,
        "tracking.fields.browser_version": config.tracking.fields.browser_version,
        "tracking.fields.referer_url": config.tracking.fields.referer_url,
        "tracking.fields.device_type": config.tracking.fields.device_type,
        "validate_config": config.validate_config,
    });
    let fixtures: Value = require(serde_json::from_str(DEFAULTS), "config fixtures");
    let cases = fixtures["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("missing config fixture cases"));
    assert!(!cases.is_empty());
    for case in cases {
        let id = string(&case["id"], "config defaults");
        assert_eq!(
            actual.get(string(&case["key"], id)),
            Some(&case["expected"]),
            "{id}"
        );
    }
}
