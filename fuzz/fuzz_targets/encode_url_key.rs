#![no_main]

use laravel_rust_short_url_core::url::{encode_url_key, validate_url_key};
use libfuzzer_sys::fuzz_target;
use url::form_urlencoded;

fuzz_target!(|key: &str| {
    let raw = validate_url_key(key);
    if let Ok(encoded) = encode_url_key(key) {
        assert!(raw.is_ok());
        assert!((1..=255).contains(&encoded.len()));
        assert!(!encoded.contains(['/', '\\']));
        assert!(!encoded.bytes().any(|byte| byte.is_ascii_control()));
        assert!(!matches!(encoded.as_str(), "." | ".."));
        assert!(validate_url_key(&encoded).is_ok());

        let query = format!("key={encoded}");
        let mut pairs = form_urlencoded::parse(query.as_bytes());
        let Some((name, decoded)) = pairs.next() else {
            panic!("encoded key lost its query value");
        };
        assert_eq!(name, "key");
        assert_eq!(decoded, key);
        assert!(pairs.next().is_none());
        assert_eq!(encode_url_key(&decoded), Ok(encoded));
    } else if raw.is_ok() {
        let expanded = form_urlencoded::byte_serialize(key.as_bytes())
            .collect::<String>()
            .replace('*', "%2A");
        assert!(expanded.len() > 255);
    }
});
