# Troubleshooting

Diagnose common compilation, configuration, link creation, and redirect failures in `laravel-rust-short-url`.

## Compilation fails when `default-features = false` has no driver

- **Symptom:** `cargo check` fails inside `laravel-rust-database` after disabling default features on `laravel-rust-short-url`.
- **Cause:** `laravel-rust` 0.3 requires at least one database driver feature (`postgres`, `mysql`, or `sqlite`) when its database layer is enabled.
- **Fix:** Keep the default `postgres` feature, or specify `default-features = false, features = ["sqlite"]` (or `["mysql"]`) on `laravel-rust-short-url`.

## `ShortUrlError::DisallowedScheme` or `InvalidDestinationUrl`

- **Symptom:** Link creation returns `ShortUrlError::DisallowedScheme` or `ShortUrlError::InvalidDestinationUrl`.
- **Cause:** The destination is missing an `http://` or `https://` scheme, has leading/trailing whitespace or control characters, uses a protocol-relative URL (`//example.com`), includes embedded `user:pass@` credentials, uses backslashes in the authority, or uses `http://` when `allowed_url_schemes` only allows `["https://"]`.
- **Fix:** Normalize and validate user-supplied destinations as absolute `http://` or `https://` URLs with a host and no credentials before passing them to `destination_url`.

## `ShortUrlError::DuplicateUrlKey` or `KeyGenerationExhausted`

- **Symptom:** `make().await` returns `DuplicateUrlKey` or `KeyGenerationExhausted`.
- **Cause:** An explicit `url_key` or explicit `generate_key_using(seed)` already exists in `short_urls`, or random key generation hit collisions on every attempt up to `max_key_generation_attempts`.
- **Fix:** Choose an unused custom key, increase `key_length` (at least `5`, or `8+` for high-volume tables), widen `alphabet`, or increase `ShortUrlConfig::max_key_generation_attempts`.

## Redirect route returns HTTP `404` for an existing link

- **Symptom:** `GET /short/<key>` returns `404` even though the row exists in `short_urls`.
- **Cause:** One of five conditions triggered fail-closed handling:
  1. `single_use` is `true` and a visit row already exists for the link.
  2. `activated_at` is in the future relative to `laravel::now()`.
  3. `deactivated_at` is in the past relative to `laravel::now()`.
  4. The stored `destination_url` or `redirect_status_code` failed redirect-time re-validation.
  5. `url_key` was stored with a different percent-encoding than the request path segment.
- **Fix:** Inspect `activated_at`, `deactivated_at`, `single_use`, existing rows in `short_url_visits`, and the exact `url_key` value. Always create links through `ShortUrlService::builder()` so `url_key` and `destination_url` are canonically encoded and validated.

## `ShortUrlError::ConfigValidation` during application boot

- **Symptom:** `Application::boot` fails when `SHORT_URL_VALIDATE_CONFIG=true`.
- **Cause:** `key_length < 3`, `key_salt` is empty, `alphabet` has fewer than 16 distinct URL-safe ASCII characters, `allowed_url_schemes` is empty or contains a non-HTTP(S) scheme, `default_url` contains a query or fragment, or `max_key_generation_attempts == 0`.
- **Fix:** Inspect the `field` and `message` fields of `ShortUrlError::ConfigValidation` and update your environment variables or `ShortUrlConfig`.

## Visitor IP address is `None` in `short_url_visits`

- **Symptom:** Visit rows are recorded, but `ip_address` is `NULL` (`None`).
- **Cause:** Either `track_visits` is `false` or `track_ip_address` is `false` on the `ShortUrl` record. Both flags must be `true` for the IP address to be stored.
- **Fix:** Enable both `track_visits(true)` and `track_ip_address(true)` (or set `SHORT_URL_TRACK_VISITS=true` and `SHORT_URL_TRACK_IP_ADDRESS=true`).

## Root prefix route shadows application routes

- **Symptom:** Setting `SHORT_URL_PREFIX=/` or `none` catches paths intended for other handlers.
- **Cause:** `/{shortURLKey}` matches any single-segment `GET` path.
- **Fix:** Use a dedicated prefix such as `/short` or `/go`, or set `SHORT_URL_DISABLE_DEFAULT_ROUTE=true` and mount `handle_redirect` last with `register_routes`.
