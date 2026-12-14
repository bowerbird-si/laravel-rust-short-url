#![no_main]
#![forbid(unsafe_code)]

use laravel_rust_short_url_core::url::{validate_destination_url, validate_redirect_destination};
use libfuzzer_sys::fuzz_target;
use url::Url;

fuzz_target!(|input: &str| {
    let allowed = ["http://".to_owned(), "https://".to_owned()];
    for secure in [false, true] {
        if let Ok(value) = validate_destination_url(input, &allowed, secure) {
            assert_eq!(
                validate_redirect_destination(&value).as_deref(),
                Ok(value.as_str())
            );
            assert!(!value.bytes().any(|byte| byte.is_ascii_control()));
            let parsed = Url::parse(&value).unwrap();
            assert!(matches!(parsed.scheme(), "http" | "https"));
            assert!(!secure || parsed.scheme() == "https");
            assert!(parsed.host().is_some());
            assert!(parsed.username().is_empty() && parsed.password().is_none());
        }
    }
});
