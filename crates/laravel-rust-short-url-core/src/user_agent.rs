//! Visit metadata corresponding to PHP's `UserAgentDriver` and `ParserPhpDriver`.

use std::{fmt, str::FromStr};

/// The mobile value from PHP's `ShortURLVisit::DEVICE_TYPE_MOBILE`.
pub const DEVICE_TYPE_MOBILE: &str = "mobile";
/// The desktop value from PHP's `ShortURLVisit::DEVICE_TYPE_DESKTOP`.
pub const DEVICE_TYPE_DESKTOP: &str = "desktop";
/// The tablet value from PHP's `ShortURLVisit::DEVICE_TYPE_TABLET`.
pub const DEVICE_TYPE_TABLET: &str = "tablet";
/// The robot value from PHP's `ShortURLVisit::DEVICE_TYPE_ROBOT`.
pub const DEVICE_TYPE_ROBOT: &str = "robot";

/// Device categories stored by PHP's `ShortURLVisit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DeviceType {
    /// A phone or similar handheld device.
    Mobile,
    /// A desktop or laptop computer.
    Desktop,
    /// A tablet device.
    Tablet,
    /// An automated client.
    Robot,
}

impl DeviceType {
    /// Returns the PHP visit model's stored device type.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mobile => DEVICE_TYPE_MOBILE,
            Self::Desktop => DEVICE_TYPE_DESKTOP,
            Self::Tablet => DEVICE_TYPE_TABLET,
            Self::Robot => DEVICE_TYPE_ROBOT,
        }
    }
}

impl fmt::Display for DeviceType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A stored device type outside PHP's `ShortURLVisit` constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
#[error("Unknown short URL visit device type.")]
pub struct UnknownDeviceType;

impl FromStr for DeviceType {
    type Err = UnknownDeviceType;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            DEVICE_TYPE_MOBILE => Ok(Self::Mobile),
            DEVICE_TYPE_DESKTOP => Ok(Self::Desktop),
            DEVICE_TYPE_TABLET => Ok(Self::Tablet),
            DEVICE_TYPE_ROBOT => Ok(Self::Robot),
            _ => Err(UnknownDeviceType),
        }
    }
}

/// Metadata returned from PHP's `UserAgentDriver` accessors.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct ParsedUserAgent {
    /// Reported operating system, if recognized.
    pub operating_system: Option<String>,
    /// Reported operating system version, if recognized.
    pub operating_system_version: Option<String>,
    /// Reported browser or robot, if recognized.
    pub browser: Option<String>,
    /// Reported browser or robot version, if recognized.
    pub browser_version: Option<String>,
    /// Reported device category, if recognized.
    pub device_type: Option<DeviceType>,
}

/// Rust equivalent of PHP's `UserAgentDriver` interface.
pub trait UserAgentDriver: Send + Sync {
    /// Inspects the optional User-Agent header and returns the available metadata.
    fn parse(&self, user_agent: Option<&str>) -> ParsedUserAgent;
}

/// Bounded token parser for common clients reported by PHP's `ParserPhpDriver`.
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultUserAgentDriver;

impl UserAgentDriver for DefaultUserAgentDriver {
    fn parse(&self, user_agent: Option<&str>) -> ParsedUserAgent {
        let input = user_agent.unwrap_or_default();
        let length = input.floor_char_boundary(input.len().min(2048));
        let input = &input[..length];
        if crate::url::has_controls(input) {
            return ParsedUserAgent::default();
        }

        for (marker, name) in [
            ("Googlebot-Image/", "Googlebot Image"),
            ("Googlebot/", "Googlebot"),
        ] {
            if let Some(version) = version_after(input, marker) {
                return ParsedUserAgent {
                    browser: Some(name.into()),
                    browser_version: Some(version.into()),
                    device_type: Some(DeviceType::Robot),
                    ..ParsedUserAgent::default()
                };
            }
        }

        let (os, os_version, device) = if input.contains("iPad") {
            ("iOS", version_after(input, "CPU OS "), DeviceType::Tablet)
        } else if input.contains("iPhone") || input.contains("iPod") {
            ("iOS", version_after(input, "iPhone OS "), DeviceType::Mobile)
        } else if let Some(version) = version_after(input, "Android ") {
            let device = if input.contains("Nexus 9") || !input.contains("Mobile") {
                DeviceType::Tablet
            } else {
                DeviceType::Mobile
            };
            ("Android", Some(version), device)
        } else if input.contains("Macintosh") {
            ("OS X", None, DeviceType::Desktop)
        } else if input.contains("Windows NT") {
            ("Windows", None, DeviceType::Desktop)
        } else if input.contains("Linux") {
            ("Linux", None, DeviceType::Desktop)
        } else {
            return ParsedUserAgent::default();
        };

        let browser = [
            ("Edg/", "Edge"),
            ("Firefox/", "Firefox"),
            ("FxiOS/", "Firefox"),
            ("Chrome/", "Chrome"),
            ("CriOS/", "Chrome"),
            ("Version/", "Safari"),
        ]
        .into_iter()
        .find_map(|(marker, name)| version_after(input, marker).map(|version| (name, version)));
        let (browser, browser_version) = match browser {
            Some(("Chrome", version)) if version.ends_with(".0.0.0") => (
                Some("Chrome".into()),
                Some(version.trim_end_matches(".0.0.0").into()),
            ),
            Some((name, version)) => (Some(name.into()), Some(version.into())),
            None => (None, None),
        };
        ParsedUserAgent {
            operating_system: Some(os.into()),
            operating_system_version: os_version.map(|version| version.replace('_', ".")),
            browser,
            browser_version,
            device_type: Some(device),
        }
    }
}

fn version_after<'a>(input: &'a str, marker: &str) -> Option<&'a str> {
    let tail = input.split_once(marker)?.1;
    let end = tail
        .find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | '_'))
        .unwrap_or(tail.len());
    let version = &tail[..end];
    version
        .as_bytes()
        .first()
        .filter(|byte| byte.is_ascii_digit())
        .map(|_| version)
}
