#![no_main]
#![forbid(unsafe_code)]

use laravel_rust_short_url_core::url::{forward_query_params, validate_redirect_destination};
use libfuzzer_sys::fuzz_target;
use url::Url;

fuzz_target!(|input: &str| {
    let (destination, query) = input
        .split_once('\n')
        .unwrap_or(("https://example.test/target#example", input));
    if let Ok(forwarded) = forward_query_params(destination, Some(query)) {
        let baseline = validate_redirect_destination(destination).unwrap();
        let original = Url::parse(&baseline).unwrap();
        let result = Url::parse(&forwarded).unwrap();
        assert_eq!(
            (
                original.scheme(),
                original.host(),
                original.port(),
                original.path(),
                original.fragment()
            ),
            (
                result.scheme(),
                result.host(),
                result.port(),
                result.path(),
                result.fragment()
            ),
        );
        assert!(!forwarded.bytes().any(|byte| byte.is_ascii_control()));
    }
});
