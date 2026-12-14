//! Rust port of ashallendesign/short-url: short URLs with database storage, redirects, visit tracking, and query forwarding.
//!
//! Upstream: <https://github.com/ash-jc-allen/short-url>
//!
//! ```
//! assert_eq!(laravel_rust_short_url::version(), env!("CARGO_PKG_VERSION"));
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// The version of this crate.
///
/// ```
/// assert!(!laravel_rust_short_url::version().is_empty());
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
