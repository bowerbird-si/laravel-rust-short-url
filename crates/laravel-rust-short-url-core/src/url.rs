//! The destination, key, and redirect checks used by PHP's `Builder` and controller.

use ::url::{Url, form_urlencoded};

use crate::ShortUrlError;

const HTTP_SCHEMES: [&str; 2] = ["http://", "https://"];

fn invalid(reason: impl Into<String>) -> ShortUrlError {
    ShortUrlError::InvalidDestinationUrl {
        reason: reason.into(),
    }
}

pub(crate) fn has_controls(value: &str) -> bool {
    value.bytes().any(|byte| byte.is_ascii_control())
}

/// Validates PHP's `Builder::destinationUrl` input and optionally upgrades its scheme.
///
/// ```
/// use laravel_rust_short_url_core::url::validate_destination_url;
///
/// # fn main() -> Result<(), laravel_rust_short_url_core::ShortUrlError> {
/// let url = validate_destination_url("http://example.com", &["http://".into()], true)?;
/// assert_eq!(url, "https://example.com");
/// # Ok(())
/// # }
/// ```
pub fn validate_destination_url(
    raw: &str,
    allowed_schemes: &[String],
    enforce_https: bool,
) -> Result<String, ShortUrlError> {
    validate_destination(
        raw,
        |prefix| allowed_schemes.iter().any(|s| s == prefix),
        enforce_https,
    )
}

/// Revalidates a stored destination before PHP's controller would emit a redirect.
pub fn validate_redirect_destination(stored_destination_url: &str) -> Result<String, ShortUrlError> {
    validate_destination(
        stored_destination_url,
        |prefix| HTTP_SCHEMES.contains(&prefix),
        false,
    )
}

fn validate_destination(
    raw: &str,
    allows: impl FnOnce(&str) -> bool,
    enforce_https: bool,
) -> Result<String, ShortUrlError> {
    if raw.is_empty() || raw.trim() != raw || has_controls(raw) || raw.starts_with("//") {
        return Err(invalid(
            "expected an absolute URL without whitespace at its edges or control bytes",
        ));
    }

    let parsed = Url::parse(raw).map_err(|error| invalid(error.to_string()))?;
    let scheme = parsed.scheme();
    let prefix = match scheme {
        "http" => "http://",
        "https" => "https://",
        _ => {
            return Err(ShortUrlError::DisallowedScheme {
                scheme: scheme.into(),
            });
        }
    };
    if !allows(prefix) {
        return Err(ShortUrlError::DisallowedScheme {
            scheme: scheme.into(),
        });
    }

    let (_, after_scheme) = raw.split_once(':').ok_or_else(|| invalid("missing scheme"))?;
    let authority_and_path = after_scheme
        .strip_prefix("//")
        .ok_or_else(|| invalid("missing authority"))?;
    let authority_end = authority_and_path
        .find(['/', '?', '#'])
        .unwrap_or(authority_and_path.len());
    let authority = &authority_and_path[..authority_end];
    if authority.is_empty()
        || authority.contains(['\\', '@'])
        || parsed.host_str().is_none_or(str::is_empty)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(invalid(
            "expected a host without credentials or authority backslashes",
        ));
    }

    let parsed = if enforce_https && scheme == "http" {
        Url::parse(&format!("https:{after_scheme}")).map_err(|error| invalid(error.to_string()))?
    } else {
        parsed
    };
    let mut serialized = parsed.as_str().to_owned();
    if parsed.path() == "/" && !authority_and_path[authority_end..].starts_with('/') {
        serialized.remove(parsed[..::url::Position::BeforePath].len());
    }
    if has_controls(&serialized) {
        return Err(invalid("serialized URL contains control bytes"));
    }
    Ok(serialized)
}

/// Appends request query pairs as PHP's redirect controller does, preserving the destination fragment.
pub fn forward_query_params(
    destination_url: &str,
    incoming_query: Option<&str>,
) -> Result<String, ShortUrlError> {
    let destination = validate_redirect_destination(destination_url)?;
    let Some(query) = incoming_query.filter(|query| !query.is_empty()) else {
        return Ok(destination);
    };
    let encoded = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form_urlencoded::parse(query.as_bytes()))
        .finish();
    if encoded.is_empty() {
        return Ok(destination);
    }

    let original = Url::parse(&destination).map_err(|error| invalid(error.to_string()))?;
    let (head, fragment) = destination
        .split_once('#')
        .map_or((destination.as_str(), ""), |(head, _)| {
            (head, &destination[head.len()..])
        });
    let separator = match original.query() {
        Some("") => "",
        Some(_) => "&",
        None => "?",
    };
    let result = validate_redirect_destination(&format!("{head}{separator}{encoded}{fragment}"))?;
    let parsed = Url::parse(&result).map_err(|error| invalid(error.to_string()))?;
    if (
        original.scheme(),
        original.host(),
        original.port(),
        original.path(),
    ) != (parsed.scheme(), parsed.host(), parsed.port(), parsed.path())
    {
        return Err(invalid("query forwarding changed the destination"));
    }
    Ok(result)
}

fn invalid_key(reason: &str) -> ShortUrlError {
    ShortUrlError::InvalidUrlKey {
        reason: reason.into(),
    }
}

/// Checks a key supplied to PHP's `Builder::urlKey` before encoding it.
pub fn validate_url_key(key: &str) -> Result<(), ShortUrlError> {
    if key.is_empty() || key.len() > 255 {
        return Err(invalid_key("expected 1 to 255 bytes"));
    }
    if has_controls(key) || key.contains(['/', '\\']) || matches!(key, "." | "..") {
        return Err(invalid_key(
            "key must be a single path segment without control bytes",
        ));
    }
    Ok(())
}

/// Encodes a key as PHP's `Builder::urlKey` does, using PHP's `urlencode` rules.
pub fn encode_url_key(key: &str) -> Result<String, ShortUrlError> {
    validate_url_key(key)?;
    let encoded = form_urlencoded::byte_serialize(key.as_bytes())
        .collect::<String>()
        .replace('*', "%2A");
    validate_url_key(&encoded)?;
    Ok(encoded)
}

/// Checks the encoded path segment written by a builder callback.
pub(crate) fn validate_encoded_key(key: &str) -> Result<(), ShortUrlError> {
    validate_url_key(key)?;
    let decoded = form_urlencoded::parse(format!("key={key}").as_bytes())
        .next()
        .map(|(_, value)| value.into_owned())
        .ok_or_else(|| invalid_key("expected an encoded key"))?;
    if encode_url_key(&decoded)? != key {
        return Err(invalid_key("expected a canonical form-encoded key"));
    }
    Ok(())
}

/// Validates PHP's `Builder::redirectStatusCode` input against the supported HTTP redirects.
pub fn validate_redirect_status_code(code: i32) -> Result<u16, ShortUrlError> {
    if matches!(code, 301 | 302 | 303 | 307 | 308) {
        return u16::try_from(code).map_err(|_| ShortUrlError::InvalidRedirectStatusCode { code });
    }
    Err(ShortUrlError::InvalidRedirectStatusCode { code })
}
