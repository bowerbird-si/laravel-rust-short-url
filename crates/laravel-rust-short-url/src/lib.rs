//! Rust port of ashallendesign/short-url: short URLs with database storage, redirects, visit tracking, and query forwarding.
//!
//! Register [`ShortUrlServiceProvider`], migrate the database, then resolve [`ShortUrlService`]
//! to create links. Enable the Cargo feature for your database driver.
#![forbid(unsafe_code)]
#![deny(missing_docs, clippy::unwrap_used, clippy::expect_used)]

mod config;
mod events;
mod http;
mod provider;
mod records;
mod resolver;
mod service;
mod store;

pub use config::ShortUrlSettings;
pub use events::ShortUrlVisited;
pub use http::{handle_redirect, register_routes};
pub use laravel_rust_short_url_core::{
    CsprngKeyGenerator, DefaultUserAgentDriver, DeviceType, HashidsKeyGenerator, NewShortUrl,
    NewShortUrlVisit, ParsedUserAgent, ShortUrl, ShortUrlBuilder, ShortUrlConfig, ShortUrlError,
    ShortUrlVisit, Timestamp, TrackingConfig, TrackingFieldsConfig, UrlKeyGenerator, UserAgentDriver,
    VisitRequest,
};
pub use provider::{ShortUrlServiceProvider, migrations};
pub use resolver::ShortUrlResolver;
pub use service::{ShortUrlMaker, ShortUrlService};
pub use store::ShortUrlStore;

/// The version of this crate.
///
/// ```
/// assert!(!laravel_rust_short_url::version().is_empty());
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
