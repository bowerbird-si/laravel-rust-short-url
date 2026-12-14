#![no_main]
#![forbid(unsafe_code)]

use laravel_rust_short_url_core::{DefaultUserAgentDriver, DeviceType, UserAgentDriver};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &str| {
    let parsed = DefaultUserAgentDriver.parse(Some(input));
    let end = input.floor_char_boundary(input.len().min(2048));
    assert_eq!(parsed, DefaultUserAgentDriver.parse(Some(&input[..end])));
    if parsed.device_type == Some(DeviceType::Robot) {
        assert!(parsed.operating_system.is_none());
        assert!(parsed.operating_system_version.is_none());
    }
});
