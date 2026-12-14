# Security

Trust boundaries, redirect and tracking safeguards enforced by `laravel-rust-short-url`, and the security controls your application remains responsible for.

See [`design/threat-model.md`](../design/threat-model.md) for the full threat model and [`SECURITY.md`](../SECURITY.md) for how to report vulnerabilities privately.

## What this package enforces

### Destination and redirect validation

- Every destination URL is parsed and validated to require an absolute `http://` or `https://` URL with a non-empty host.
- Non-HTTP(S) schemes (including `javascript:`, `data:`, `vbscript:`, and `file:`), protocol-relative URLs (`//example.com`), embedded credentials (`user:pass@host`), authority backslashes, and ASCII control bytes (`\r`, `\n`, `\0`) are rejected.
- Attributes modified inside a `before_create` callback are re-validated before persisting.
- Before emitting any HTTP `Location` header, `handle_redirect` and `ShortUrlStore::record_visit_and_claim` re-validate the stored `destination_url` and `redirect_status_code`. Tampered or invalid stored rows fail closed with HTTP `404` and record no visit or event.

### Query parameter forwarding

- Incoming query pairs are parsed and re-encoded with form-urlencoded rules and inserted before any `#fragment`.
- After appending query parameters, the resulting URL is re-parsed and verified to keep the exact same scheme, host, port, and path as the link owner's stored destination URL.

### Key generation and collision retries

- Unseeded keys are generated from the operating system CSPRNG (`getrandom`) with unbiased rejection sampling over the configured alphabet. Entropy errors fail closed rather than falling back to a weak PRNG.
- `ShortUrlStore::create` retries collisions up to `max_key_generation_attempts`, covering both pre-insert checks and database unique-constraint conflicts under concurrent writers.
- Explicit keys (`url_key`) and explicit Hashids seeds (`generate_key_using`) are deterministic; use unseeded keys with a larger `key_length` when links must not be guessable.

### Atomic single-use claiming and cache headers

- `ShortUrlStore::record_visit_and_claim` claims single-use links and inserts the visit record inside a single database transaction with parent-row locking and retry handling so concurrent requests cannot redeem a single-use link twice.
- Single-use and expiring redirects, as well as all `404` responses, include `Cache-Control: private, no-store` so shared caches do not serve a redeemed or expired redirect or cache a `404` past `activated_at`.

### Visit tracking privacy and bounded input parsing

- Visitor IP addresses are stored only when both `track_visits` and `track_ip_address` are `true` on the link. When `track_visits` is `false`, all seven tracking columns remain `NULL`.
- `Referer` headers containing control characters or exceeding 2048 bytes are discarded.
- `DefaultUserAgentDriver` inspects at most 2048 bytes using bounded string matching without backtracking regular expressions.

## What your application must still do

- **Authorize link creation:** Restrict who can create or edit short URLs. A URL shortener redirects visitors to external HTTP(S) hosts chosen at creation time; add a destination host allowlist if users should not redirect to arbitrary domains.
- **Rate limit endpoints:** Apply rate-limiting middleware to link creation endpoints and, where appropriate, to the redirect route via `ShortUrlServiceProvider::with_middleware`.
- **Configure trusted proxies:** `handle_redirect` reads the client IP from Laravel's `Request::ip()`. Configure your application's trusted-proxy policy accurately if IP tracking is enabled.
- **Manage visit data retention:** Define retention and deletion policies for `short_url_visits` rows (especially when IP addresses or referer URLs are enabled).
- **Size keys for secret links:** The default `key_length = 5` targets short public links, not unguessable capability tokens. Increase `key_length` (for example `16` or more) for links that grant private access.
