//! Framework-free URL building, redirection, and visit rules for `ashallendesign/short-url`.
//!
//! ```
//! use laravel_rust_short_url_core::{ShortUrlBuilder, ShortUrlConfig, Timestamp};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let now = "2026-06-15T12:00:00Z".parse::<Timestamp>()?;
//! let link = ShortUrlBuilder::new(ShortUrlConfig::default(), "https://example.test")?
//!     .destination_url("https://example.com/docs")
//!     .url_key("docs")
//!     .to_attributes(now)?;
//! assert_eq!(link.default_short_url, "https://example.test/short/docs");
//! # Ok(())
//! # }
//! ```

pub mod builder;
pub mod config;
pub mod error;
pub mod key_generator;
pub mod models;
pub mod url;
pub mod user_agent;

pub use builder::ShortUrlBuilder;
pub use config::{ShortUrlConfig, TrackingConfig, TrackingFieldsConfig};
pub use error::ShortUrlError;
pub use jiff::Timestamp;
pub use key_generator::{CsprngKeyGenerator, HashidsKeyGenerator, UrlKeyGenerator};
pub use models::{NewShortUrl, NewShortUrlVisit, ShortUrl, ShortUrlVisit, VisitRequest};
pub use user_agent::{DefaultUserAgentDriver, DeviceType, ParsedUserAgent, UserAgentDriver};
