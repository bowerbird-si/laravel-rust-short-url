//! Framework-free records corresponding to PHP's `ShortURL` and `ShortURLVisit` models.

use crate::{
    ShortUrlError, Timestamp,
    url::has_controls,
    user_agent::{DeviceType, UserAgentDriver},
};

/// Maximum byte length for stored visit IP, browser, and operating system fields.
pub const MAX_VISIT_FIELD_BYTES: usize = 255;

/// Maximum byte length for a recorded referer.
pub const MAX_REFERER_BYTES: usize = 2048;

/// A persisted PHP `ShortURL` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortUrl {
    /// Database record identifier.
    pub id: i64,
    /// Validated redirect destination.
    pub destination_url: String,
    /// Public URL for this short link.
    pub default_short_url: String,
    /// Encoded lookup key.
    pub url_key: String,
    /// Whether the link can be used once.
    pub single_use: bool,
    /// Whether request query pairs are forwarded.
    pub forward_query_params: bool,
    /// Whether to collect visit details.
    pub track_visits: bool,
    /// HTTP redirect status.
    pub redirect_status_code: u16,
    /// Whether to record this visit field. Client IP address.
    pub track_ip_address: bool,
    /// Whether to record this visit field. Parsed operating system.
    pub track_operating_system: bool,
    /// Whether to record this visit field. Parsed operating system version.
    pub track_operating_system_version: bool,
    /// Whether to record this visit field. Parsed browser.
    pub track_browser: bool,
    /// Whether to record this visit field. Parsed browser version.
    pub track_browser_version: bool,
    /// Whether to record this visit field. Request referer.
    pub track_referer_url: bool,
    /// Whether to record this visit field. Parsed device category.
    pub track_device_type: bool,
    /// First instant when access is allowed.
    pub activated_at: Timestamp,
    /// Last instant when access is allowed, if set.
    pub deactivated_at: Option<Timestamp>,
    /// Time the single-use link was redeemed, if recorded.
    pub redeemed_at: Option<Timestamp>,
    /// Time the record was created.
    pub created_at: Timestamp,
    /// Time the record was last updated.
    pub updated_at: Timestamp,
}

/// Unpersisted attributes from PHP's `Builder::toArray`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewShortUrl {
    /// Validated redirect destination.
    pub destination_url: String,
    /// Public URL for this short link.
    pub default_short_url: String,
    /// Encoded lookup key.
    pub url_key: String,
    /// Whether the link can be used once.
    pub single_use: bool,
    /// Whether request query pairs are forwarded.
    pub forward_query_params: bool,
    /// Whether to collect visit details.
    pub track_visits: bool,
    /// HTTP redirect status.
    pub redirect_status_code: u16,
    /// Whether to record this visit field. Client IP address.
    pub track_ip_address: bool,
    /// Whether to record this visit field. Parsed operating system.
    pub track_operating_system: bool,
    /// Whether to record this visit field. Parsed operating system version.
    pub track_operating_system_version: bool,
    /// Whether to record this visit field. Parsed browser.
    pub track_browser: bool,
    /// Whether to record this visit field. Parsed browser version.
    pub track_browser_version: bool,
    /// Whether to record this visit field. Request referer.
    pub track_referer_url: bool,
    /// Whether to record this visit field. Parsed device category.
    pub track_device_type: bool,
    /// First instant when access is allowed.
    pub activated_at: Timestamp,
    /// Last instant when access is allowed, if set.
    pub deactivated_at: Option<Timestamp>,
}

/// A persisted PHP `ShortURLVisit` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortUrlVisit {
    /// Database record identifier.
    pub id: i64,
    /// Parent short URL identifier.
    pub short_url_id: i64,
    /// Client IP address. Present when enabled and available.
    pub ip_address: Option<String>,
    /// Parsed operating system. Present when enabled and available.
    pub operating_system: Option<String>,
    /// Parsed operating system version. Present when enabled and available.
    pub operating_system_version: Option<String>,
    /// Parsed browser. Present when enabled and available.
    pub browser: Option<String>,
    /// Parsed browser version. Present when enabled and available.
    pub browser_version: Option<String>,
    /// Request referer. Present when enabled and available.
    pub referer_url: Option<String>,
    /// Parsed device category. Present when enabled and available.
    pub device_type: Option<DeviceType>,
    /// Time of the visit.
    pub visited_at: Timestamp,
    /// Time the record was created.
    pub created_at: Timestamp,
    /// Time the record was last updated.
    pub updated_at: Timestamp,
}

/// Unpersisted visit attributes prepared by PHP's resolver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewShortUrlVisit {
    /// Parent short URL identifier.
    pub short_url_id: i64,
    /// Client IP address. Present when enabled and available.
    pub ip_address: Option<String>,
    /// Parsed operating system. Present when enabled and available.
    pub operating_system: Option<String>,
    /// Parsed operating system version. Present when enabled and available.
    pub operating_system_version: Option<String>,
    /// Parsed browser. Present when enabled and available.
    pub browser: Option<String>,
    /// Parsed browser version. Present when enabled and available.
    pub browser_version: Option<String>,
    /// Request referer. Present when enabled and available.
    pub referer_url: Option<String>,
    /// Parsed device category. Present when enabled and available.
    pub device_type: Option<DeviceType>,
    /// Time of the visit.
    pub visited_at: Timestamp,
}

/// The request metadata read by PHP's resolver and redirect controller.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct VisitRequest {
    /// Client IP supplied by the adapter.
    pub ip_address: Option<String>,
    /// Raw User-Agent header.
    pub user_agent: Option<String>,
    /// Raw Referer header.
    pub referer_url: Option<String>,
    /// Raw request query without a leading question mark.
    pub query_string: Option<String>,
}

impl ShortUrl {
    /// Attaches the identifier and timestamps returned by storage.
    pub fn from_attributes(
        id: i64,
        attributes: NewShortUrl,
        created_at: Timestamp,
        updated_at: Timestamp,
    ) -> Self {
        Self {
            id,
            destination_url: attributes.destination_url,
            default_short_url: attributes.default_short_url,
            url_key: attributes.url_key,
            single_use: attributes.single_use,
            forward_query_params: attributes.forward_query_params,
            track_visits: attributes.track_visits,
            redirect_status_code: attributes.redirect_status_code,
            track_ip_address: attributes.track_ip_address,
            track_operating_system: attributes.track_operating_system,
            track_operating_system_version: attributes.track_operating_system_version,
            track_browser: attributes.track_browser,
            track_browser_version: attributes.track_browser_version,
            track_referer_url: attributes.track_referer_url,
            track_device_type: attributes.track_device_type,
            activated_at: attributes.activated_at,
            deactivated_at: attributes.deactivated_at,
            redeemed_at: None,
            created_at,
            updated_at,
        }
    }

    /// Returns the global recording flag, as in PHP's `ShortURL::trackingEnabled`.
    pub fn tracking_enabled(&self) -> bool {
        self.track_visits
    }

    /// Lists the configured fields in PHP's `ShortURL::trackingFields` order.
    pub fn tracking_fields(&self) -> Vec<&'static str> {
        [
            (self.track_ip_address, "ip_address"),
            (self.track_operating_system, "operating_system"),
            (self.track_operating_system_version, "operating_system_version"),
            (self.track_browser, "browser"),
            (self.track_browser_version, "browser_version"),
            (self.track_referer_url, "referer_url"),
            (self.track_device_type, "device_type"),
        ]
        .into_iter()
        .filter_map(|(enabled, field)| enabled.then_some(field))
        .collect()
    }
}

impl NewShortUrl {
    /// Checks an explicit key against storage as PHP's `Builder::checkKeyDoesNotExist` does.
    ///
    /// The adapter must still enforce uniqueness at insertion.
    pub fn check_key_available(
        &self,
        exists: impl FnOnce(&str) -> Result<bool, ShortUrlError>,
    ) -> Result<(), ShortUrlError> {
        if exists(&self.url_key)? {
            return Err(ShortUrlError::DuplicateUrlKey {
                key: self.url_key.clone(),
            });
        }
        Ok(())
    }
}

impl ShortUrlVisit {
    /// Attaches the identifier and timestamps returned by storage.
    pub fn from_attributes(
        id: i64,
        attributes: NewShortUrlVisit,
        created_at: Timestamp,
        updated_at: Timestamp,
    ) -> Self {
        Self {
            id,
            short_url_id: attributes.short_url_id,
            ip_address: attributes.ip_address,
            operating_system: attributes.operating_system,
            operating_system_version: attributes.operating_system_version,
            browser: attributes.browser,
            browser_version: attributes.browser_version,
            referer_url: attributes.referer_url,
            device_type: attributes.device_type,
            visited_at: attributes.visited_at,
            created_at,
            updated_at,
        }
    }
}

/// Applies PHP's resolver access rules to a visit count observed at the given time.
///
/// The adapter must claim a single-use link atomically before issuing a redirect.
pub fn check_access(short_url: &ShortUrl, visit_count: u64, now: Timestamp) -> Result<(), ShortUrlError> {
    if short_url.single_use && (short_url.redeemed_at.is_some() || visit_count > 0) {
        return Err(ShortUrlError::SingleUseExhausted);
    }
    if now < short_url.activated_at {
        return Err(ShortUrlError::NotYetActive);
    }
    if short_url.deactivated_at.is_some_and(|end| now > end) {
        return Err(ShortUrlError::Deactivated);
    }
    Ok(())
}

/// Prepares the visit data written by PHP's resolver, honoring all privacy flags.
pub fn build_visit(
    short_url: &ShortUrl,
    request: &VisitRequest,
    ua_driver: &dyn UserAgentDriver,
    now: Timestamp,
) -> NewShortUrlVisit {
    let mut visit = NewShortUrlVisit {
        short_url_id: short_url.id,
        visited_at: now,
        ip_address: None,
        operating_system: None,
        operating_system_version: None,
        browser: None,
        browser_version: None,
        referer_url: None,
        device_type: None,
    };
    if !short_url.tracking_enabled() {
        return visit;
    }

    if short_url.track_ip_address {
        visit.ip_address = sanitize_visit_field(request.ip_address.clone(), MAX_VISIT_FIELD_BYTES);
    }
    if short_url.track_referer_url {
        visit.referer_url = sanitize_visit_field(request.referer_url.clone(), MAX_REFERER_BYTES);
    }
    if short_url.track_operating_system
        || short_url.track_operating_system_version
        || short_url.track_browser
        || short_url.track_browser_version
        || short_url.track_device_type
    {
        let parsed = ua_driver.parse(request.user_agent.as_deref());
        if short_url.track_operating_system {
            visit.operating_system = sanitize_visit_field(parsed.operating_system, MAX_VISIT_FIELD_BYTES);
        }
        if short_url.track_operating_system_version {
            visit.operating_system_version =
                sanitize_visit_field(parsed.operating_system_version, MAX_VISIT_FIELD_BYTES);
        }
        if short_url.track_browser {
            visit.browser = sanitize_visit_field(parsed.browser, MAX_VISIT_FIELD_BYTES);
        }
        if short_url.track_browser_version {
            visit.browser_version = sanitize_visit_field(parsed.browser_version, MAX_VISIT_FIELD_BYTES);
        }
        if short_url.track_device_type {
            visit.device_type = parsed.device_type;
        }
    }
    visit
}

fn sanitize_visit_field(value: Option<String>, max_bytes: usize) -> Option<String> {
    value.filter(|field| !field.is_empty() && field.len() <= max_bytes && !has_controls(field))
}
