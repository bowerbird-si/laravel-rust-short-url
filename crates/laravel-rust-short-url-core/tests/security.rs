//! Regression tests for boundaries around public input and persisted data.

use std::{collections::HashSet, sync::Arc};

use laravel_rust_short_url_core::{
    CsprngKeyGenerator, DefaultUserAgentDriver, HashidsKeyGenerator, NewShortUrl, ParsedUserAgent, ShortUrl,
    ShortUrlBuilder, ShortUrlConfig, ShortUrlError, Timestamp, UrlKeyGenerator, UserAgentDriver,
    VisitRequest,
    key_generator::generate_unique_key,
    models::{build_visit, check_access},
    url::{
        encode_url_key, forward_query_params, validate_destination_url, validate_redirect_destination,
        validate_redirect_status_code,
    },
};
use url::Url;

fn builder() -> Result<ShortUrlBuilder, ShortUrlError> {
    ShortUrlBuilder::new(ShortUrlConfig::default(), "https://example.test/")
}

fn now() -> Timestamp {
    Timestamp::UNIX_EPOCH
}

#[test]
fn rejects_unsafe_destinations_at_creation_and_redirect_time() {
    for input in [
        "javascript:alert(1)",
        "data:text/plain,example",
        "vbscript:example",
        "file:///example",
        "ftp://example.com/",
        "//example.com/path",
        "https:///example.com",
        "https:example.com",
        "https://example.test\\@example.com",
        "https://example.test@example.com",
        "https://user:password@example.com",
        "https://@example.com",
        " https://example.com",
        "https://example.com ",
        "https://example.com/path\r\nX-Test: value",
        "https://example.com/\0",
        "https://example.com/\x1f",
        "https://example.com/\x7f",
    ] {
        let config = ShortUrlConfig::default();
        assert!(
            validate_destination_url(input, &config.allowed_url_schemes, false).is_err(),
            "{input:?}"
        );
        assert!(validate_redirect_destination(input).is_err(), "{input:?}");
        assert!(forward_query_params(input, Some("a=b")).is_err(), "{input:?}");
    }
}

#[test]
fn scheme_only_upgrade_and_root_spelling() -> Result<(), ShortUrlError> {
    let allowed = ShortUrlConfig::default().allowed_url_schemes;
    assert_eq!(
        validate_destination_url(
            "http://example.com?next=http://example.test#http://example.test",
            &allowed,
            true
        )?,
        "https://example.com?next=http://example.test#http://example.test",
    );
    assert_eq!(
        validate_destination_url("http://example.com/", &allowed, true)?,
        "https://example.com/"
    );
    assert_eq!(
        validate_destination_url("http://example.com:80/a", &allowed, true)?,
        "https://example.com:80/a"
    );
    assert!(matches!(
        validate_destination_url("http://example.com", &["https://".into()], true),
        Err(ShortUrlError::DisallowedScheme { .. })
    ));
    Ok(())
}

#[test]
fn query_forwarding_preserves_fragment_and_url_identity() -> Result<(), Box<dyn std::error::Error>> {
    let raw = "https://example.com:8443/path?keep=yes#original";
    let moved = forward_query_params(
        raw,
        Some("keep=no&next=/#changed&header=%0D%0A&raw=x\r\nX-Test: value"),
    )?;
    assert_eq!(
        moved,
        "https://example.com:8443/path?keep=yes&keep=no&next=%2F%23changed&header=%0D%0A&raw=x%0D%0AX-Test%3A+value#original"
    );
    let (a, b) = (Url::parse(raw)?, Url::parse(&moved)?);
    assert_eq!(
        (a.scheme(), a.host(), a.port(), a.path(), a.fragment()),
        (b.scheme(), b.host(), b.port(), b.path(), b.fragment())
    );
    for query in [None, Some(""), Some("&&")] {
        assert_eq!(forward_query_params(raw, query)?, raw);
    }
    assert_eq!(
        forward_query_params("https://example.com#fragment", Some("a=b"))?,
        "https://example.com?a=b#fragment"
    );
    Ok(())
}

#[test]
fn config_rejects_unsafe_settings() {
    let mut config = ShortUrlConfig::default();
    for scheme in [
        "javascript:",
        "data:",
        "vbscript:",
        "file:",
        "ftp://",
        "custom://",
    ] {
        config.allowed_url_schemes = vec!["https://".into(), scheme.into()];
        assert!(
            matches!(config.validate(), Err(ShortUrlError::ConfigValidation { field, .. }) if field == "allowed_url_schemes"),
            "{scheme}"
        );
    }
    config.allowed_url_schemes = vec!["https://".into()];
    for url in [
        "https://user@example.com",
        "https://example.com/#fragment",
        "https://example.com/?",
        "https://example.com/\r",
        "//example.com",
        "file:///example",
    ] {
        config.default_url = Some(url.into());
        assert!(config.validate().is_err(), "{url:?}");
    }
    config.default_url = None;
    for alphabet in [
        "abc",
        "abcdefghijklmnopq ",
        "abcdefghijklmnopé",
        "abcdefghijklmnopa",
        "abcdefghijklmnop/",
    ] {
        config.alphabet = alphabet.into();
        assert!(config.validate().is_err(), "{alphabet}");
    }
    config.alphabet = ShortUrlConfig::default().alphabet;
    config.max_key_generation_attempts = 0;
    assert!(config.validate().is_err());
}

#[test]
fn key_encoding_and_status_boundaries() -> Result<(), ShortUrlError> {
    assert_eq!(encode_url_key("hello world+~*")?, "hello+world%2B%7E%2A");
    for key in [
        "",
        "/",
        "\\",
        ".",
        "..",
        "\0",
        "\x7f",
        &"a".repeat(256),
        &" ".repeat(256),
        &"é".repeat(43),
    ] {
        assert!(
            matches!(encode_url_key(key), Err(ShortUrlError::InvalidUrlKey { .. })),
            "{key:?}"
        );
    }
    for code in [301_u16, 302, 303, 307, 308] {
        assert_eq!(validate_redirect_status_code(i32::from(code))?, code);
    }
    for code in [i32::MIN, -100, 299, 300, 304, 305, 306, 399, 400, i32::MAX] {
        assert!(
            matches!(validate_redirect_status_code(code), Err(ShortUrlError::InvalidRedirectStatusCode { code: actual }) if actual == code)
        );
    }
    Ok(())
}

#[test]
fn random_keys_use_the_alphabet_and_retry_collisions() -> Result<(), ShortUrlError> {
    let alphabet = "abcdefghijklmnopqrstuvwxyz0123456789";
    let generator = CsprngKeyGenerator::new("test-salt", 16, alphabet)?;
    let mut samples = HashSet::new();
    let mut counts = [0; 36];
    for _ in 0..1024 {
        let key = generator.generate_random()?;
        assert_eq!(key.len(), 16);
        for symbol in key.chars() {
            let index = alphabet
                .find(symbol)
                .unwrap_or_else(|| panic!("unexpected symbol {symbol:?}"));
            counts[index] += 1;
        }
        assert!(samples.insert(key));
    }
    // Broad bounds keep the smoke test stable while catching absent or heavily biased symbols.
    assert!(counts.into_iter().all(|count| (300..=650).contains(&count)));
    let mut calls = 0;
    let key = generate_unique_key(&generator, 3, |_| {
        calls += 1;
        Ok(calls < 3)
    })?;
    assert_eq!(calls, 3);
    assert_eq!(key.len(), 16);
    assert!(matches!(
        generate_unique_key(&generator, 2, |_| Ok(true)),
        Err(ShortUrlError::KeyGenerationExhausted { attempts: 2 })
    ));
    assert!(matches!(
        generate_unique_key(&generator, 2, |_| Err(ShortUrlError::Store {
            message: "test".into()
        })),
        Err(ShortUrlError::Store { .. })
    ));
    Ok(())
}

#[test]
fn callback_output_is_revalidated() -> Result<(), ShortUrlError> {
    let callbacks: [fn(&mut NewShortUrl); 5] = [
        |record| record.destination_url = "data:text/plain,example".into(),
        |record| record.redirect_status_code = 200,
        |record| record.url_key = "../example".into(),
        |record| record.url_key = "%2F".into(),
        |record| record.url_key = "%2E%2E".into(),
    ];
    for callback in callbacks {
        let builder = builder()?
            .destination_url("https://example.com")
            .url_key("first")
            .before_create(callback);
        let attributes = builder.to_attributes(now())?;
        assert_eq!(attributes.url_key, "first");
        assert_eq!(attributes.destination_url, "https://example.com");
        assert_eq!(attributes.redirect_status_code, 301);
        assert!(builder.build_for_create(now()).is_err());
    }
    let link = builder()?
        .destination_url("https://example.com")
        .url_key("first")
        .before_create(|link| {
            link.url_key = "new+key".into();
            link.destination_url = "http://example.com/revised".into();
        })
        .build_for_create(now())?;
    assert_eq!(link.default_short_url, "https://example.test/short/new+key");
    assert_eq!(link.destination_url, "https://example.com/revised");
    Ok(())
}

struct FixedKey;

impl UrlKeyGenerator for FixedKey {
    fn generate_random(&self) -> Result<String, ShortUrlError> {
        Ok("fixed".into())
    }

    fn generate_key_using(&self, seed: Option<u64>) -> Result<String, ShortUrlError> {
        Ok(seed.map_or_else(|| "fixed".into(), |number| format!("fixed-{number}")))
    }
}

#[test]
fn builder_overrides_and_reset() -> Result<(), ShortUrlError> {
    let mut config = ShortUrlConfig::default();
    config.middleware = vec!["example-middleware".into()];
    let mut builder = ShortUrlBuilder::new(config, "https://example.test")?
        .destination_url("https://example.com")
        .track_operating_system_version(false)
        .key_generator(Arc::new(FixedKey))
        .generate_key_using(42)
        .before_create(|link| link.track_browser = false)
        .when(
            true,
            |builder| builder.single_use(true),
            |builder| builder.track_visits(false),
        )
        .unless(
            true,
            |builder| builder.track_visits(false),
            |builder| builder.forward_query_params(true),
        );
    let link = builder.to_attributes(now())?;
    assert_eq!(link.url_key, "fixed-42");
    assert!(link.single_use && link.forward_query_params && link.track_visits);
    assert!(!link.track_operating_system_version && link.track_browser);
    assert!(!builder.build_for_create(now())?.track_browser);
    assert_eq!(builder.prefix().as_deref(), Some("short"));
    assert_eq!(builder.middleware(), ["example-middleware"]);
    builder.reset_options();
    assert!(matches!(
        builder.to_attributes(now()),
        Err(ShortUrlError::MissingDestinationUrl)
    ));
    let link = builder
        .destination_url("https://example.com")
        .to_attributes(now())?;
    assert_ne!(link.url_key, "fixed-42");
    assert!(link.track_operating_system_version && link.track_browser);
    assert!(!link.single_use && !link.forward_query_params);
    Ok(())
}

#[test]
fn ip_requires_both_flags_and_referers_are_bounded() -> Result<(), ShortUrlError> {
    let time = now();
    let mut request = VisitRequest::default();
    request.ip_address = Some("192.0.2.42".into());
    request.referer_url = Some("https://example.test/\r\n".into());
    for enabled in [false, true] {
        for track_ip in [false, true] {
            let attributes = builder()?
                .destination_url("https://example.com")
                .url_key("example")
                .single_use(true)
                .track_visits(enabled)
                .track_ip_address(track_ip)
                .to_attributes(time)?;
            let link = ShortUrl::from_attributes(42, attributes, time, time);
            let visit = build_visit(&link, &request, &DefaultUserAgentDriver, time);
            assert_eq!(visit.ip_address.is_some(), enabled && track_ip);
            assert_eq!(visit.short_url_id, 42);
            assert_eq!(visit.visited_at, time);
            assert!(visit.referer_url.is_none());
            assert!(matches!(
                check_access(&link, 1, time),
                Err(ShortUrlError::SingleUseExhausted)
            ));
            request.referer_url = Some(format!("https://example.test/{}", "a".repeat(2048)));
        }
    }
    Ok(())
}

#[test]
fn forwarding_into_an_empty_query_uses_the_existing_separator() -> Result<(), ShortUrlError> {
    assert_eq!(
        forward_query_params("https://example.com/page?", Some("a=1"))?,
        "https://example.com/page?a=1"
    );
    assert_eq!(
        forward_query_params("https://example.com/page?keep=?", Some("a=1"))?,
        "https://example.com/page?keep=?&a=1"
    );
    Ok(())
}

#[test]
fn generated_keys_fit_after_form_encoding() -> Result<(), ShortUrlError> {
    let mut config = ShortUrlConfig::default();
    config.key_length = 255;
    config.validate()?;
    config.key_length = 256;
    assert!(
        matches!(config.validate(), Err(ShortUrlError::ConfigValidation { field, .. }) if field == "key_length")
    );

    config.alphabet.push('~');
    config.key_length = 85;
    config.validate()?;
    let random = CsprngKeyGenerator::new(&config.key_salt, 85, &config.alphabet)?;
    let hashids = HashidsKeyGenerator::new(&config.key_salt, 85, &config.alphabet)?;
    for seed in [None, Some(0), Some(u64::MAX)] {
        for generator in [&random as &dyn UrlKeyGenerator, &hashids] {
            let raw = generator.generate_key_using(seed)?;
            assert_eq!(raw.len(), 85);
            assert!(encode_url_key(&raw)?.len() <= 255);
        }
    }
    assert_eq!(random.generate_key_using(Some(0))?, hashids.encode(0));
    config.key_length = 86;
    assert!(
        matches!(config.validate(), Err(ShortUrlError::ConfigValidation { field, .. }) if field == "key_length")
    );
    assert_eq!(encode_url_key(&"~".repeat(85))?.len(), 255);
    assert!(encode_url_key(&"~".repeat(86)).is_err());
    Ok(())
}

struct EchoUserAgent;

impl UserAgentDriver for EchoUserAgent {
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

#[test]
fn visit_field_bounds_apply_to_both_user_agent_drivers() -> Result<(), ShortUrlError> {
    let attributes = builder()?
        .destination_url("https://example.com")
        .to_attributes(now())?;
    let link = ShortUrl::from_attributes(1, attributes, now(), now());
    let mut request = VisitRequest::default();
    for (field, stored) in [
        ("é".repeat(127) + "a", true),
        ("é".repeat(128), false),
        (String::new(), false),
        ("example\u{7f}".into(), false),
    ] {
        request.ip_address = Some(field.clone());
        request.user_agent = Some(field.clone());
        let visit = build_visit(&link, &request, &EchoUserAgent, now());
        for actual in [
            visit.ip_address,
            visit.operating_system,
            visit.operating_system_version,
            visit.browser,
            visit.browser_version,
        ] {
            assert_eq!(actual.as_deref(), stored.then_some(field.as_str()));
        }
    }
    for length in [255, 256] {
        let version = "1".repeat(length);
        request.user_agent = Some(format!("Mozilla/5.0 (Android {version}) Chrome/{version}"));
        let visit = build_visit(&link, &request, &DefaultUserAgentDriver, now());
        let expected = (length == 255).then_some(version.as_str());
        assert_eq!(visit.operating_system_version.as_deref(), expected);
        assert_eq!(visit.browser_version.as_deref(), expected);
    }
    Ok(())
}
