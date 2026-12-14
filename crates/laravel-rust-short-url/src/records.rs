use framework_jiff::Timestamp as DbTimestamp;
use laravel::db::{FromRow, Row, Values, values};

use crate::{NewShortUrl, NewShortUrlVisit, ShortUrl, ShortUrlError, ShortUrlVisit, Timestamp};

pub(crate) fn now() -> laravel::Result<Timestamp> {
    from_database_time(laravel::now().timestamp())
}

fn from_database_time(time: DbTimestamp) -> laravel::Result<Timestamp> {
    Ok(Timestamp::from_nanosecond(time.as_nanosecond())?)
}

fn to_database_time(time: Timestamp) -> laravel::Result<DbTimestamp> {
    Ok(DbTimestamp::from_nanosecond(time.as_nanosecond())?)
}

pub(crate) fn url_values(link: &NewShortUrl, now: Timestamp) -> laravel::Result<Values> {
    let now = to_database_time(now)?;
    Ok(values! {
        "destination_url": link.destination_url.clone(),
        "url_key": link.url_key.clone(),
        "default_short_url": link.default_short_url.clone(),
        "single_use": link.single_use,
        "forward_query_params": link.forward_query_params,
        "track_visits": link.track_visits,
        "redirect_status_code": i32::from(link.redirect_status_code),
        "track_ip_address": link.track_ip_address,
        "track_operating_system": link.track_operating_system,
        "track_operating_system_version": link.track_operating_system_version,
        "track_browser": link.track_browser,
        "track_browser_version": link.track_browser_version,
        "track_referer_url": link.track_referer_url,
        "track_device_type": link.track_device_type,
        "activated_at": to_database_time(link.activated_at)?,
        "deactivated_at": link.deactivated_at.map(to_database_time).transpose()?,
        "created_at": now,
        "updated_at": now,
    })
}

pub(crate) fn visit_values(visit: &NewShortUrlVisit) -> laravel::Result<Values> {
    let visited_at = to_database_time(visit.visited_at)?;
    Ok(values! {
        "short_url_id": visit.short_url_id,
        "ip_address": visit.ip_address.clone(),
        "operating_system": visit.operating_system.clone(),
        "operating_system_version": visit.operating_system_version.clone(),
        "browser": visit.browser.clone(),
        "browser_version": visit.browser_version.clone(),
        "referer_url": visit.referer_url.clone(),
        "device_type": visit.device_type.map(|device| device.as_str()),
        "visited_at": visited_at,
        "created_at": visited_at,
        "updated_at": visited_at,
    })
}

pub(crate) struct UrlRow(pub ShortUrl);

impl FromRow for UrlRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        let activated_at = optional_time(row, "activated_at")?.unwrap_or(Timestamp::MIN);
        let created_at = optional_time(row, "created_at")?.unwrap_or(activated_at);

        let code = row.try_get::<i32>("redirect_status_code")?;
        let redirect_status_code =
            u16::try_from(code).map_err(|_| ShortUrlError::InvalidRedirectStatusCode { code })?;
        Ok(Self(ShortUrl {
            id: row.try_get("id")?,
            destination_url: row.try_get("destination_url")?,
            default_short_url: row.try_get("default_short_url")?,
            url_key: row.try_get("url_key")?,
            single_use: row.try_get("single_use")?,
            forward_query_params: row.try_get("forward_query_params")?,
            track_visits: row.try_get("track_visits")?,
            redirect_status_code,
            track_ip_address: row.try_get("track_ip_address")?,
            track_operating_system: row.try_get("track_operating_system")?,
            track_operating_system_version: row.try_get("track_operating_system_version")?,
            track_browser: row.try_get("track_browser")?,
            track_browser_version: row.try_get("track_browser_version")?,
            track_referer_url: row.try_get("track_referer_url")?,
            track_device_type: row.try_get("track_device_type")?,
            activated_at,
            deactivated_at: optional_time(row, "deactivated_at")?,
            created_at,
            updated_at: optional_time(row, "updated_at")?.unwrap_or(created_at),
        }))
    }
}

pub(crate) struct VisitRow(pub ShortUrlVisit);

impl FromRow for VisitRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        let visited_at = from_database_time(row.try_get("visited_at")?)?;
        let created_at = optional_time(row, "created_at")?.unwrap_or(visited_at);
        let device_type: Option<String> = row.try_get("device_type")?;
        Ok(Self(ShortUrlVisit {
            id: row.try_get("id")?,
            short_url_id: row.try_get("short_url_id")?,
            ip_address: row.try_get("ip_address")?,
            operating_system: row.try_get("operating_system")?,
            operating_system_version: row.try_get("operating_system_version")?,
            browser: row.try_get("browser")?,
            browser_version: row.try_get("browser_version")?,
            referer_url: row.try_get("referer_url")?,
            device_type: device_type.map(|value| value.parse()).transpose()?,
            visited_at,
            created_at,
            updated_at: optional_time(row, "updated_at")?.unwrap_or(created_at),
        }))
    }
}

fn optional_time(row: &Row, column: &str) -> laravel::Result<Option<Timestamp>> {
    row.try_get::<Option<DbTimestamp>>(column)?
        .map(from_database_time)
        .transpose()
}
