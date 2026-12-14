# Security

Trust boundaries, redirect and tracking safeguards enforced by `laravel-rust-short-url`, and the security controls your application remains responsible for.

See [`design/threat-model.md`](../design/threat-model.md) for the full threat model and [`SECURITY.md`](../SECURITY.md) for how to report vulnerabilities privately.

## What this package enforces

### Destination and redirect validation

- Every destination URL is parsed and validated to require an absolute `http://` or `https://` URL with a non-empty host.
- Non-HTTP(S) schemes (including `javascript:`, `data:`, `vbscript:`, and `file:`), protocol-relative URLs (`//example.com`), embedded credentials (`user:pass@host`), authority backslashes, and ASCII control bytes (`\r`, `\n`, `\0`) are rejected.
- Creation validates the destination, encoded key, and status again after a `before_create` callback changes the attributes.
- The adapter revalidates the stored destination and status before sending a `Location` header. Invalid values return HTTP `404` without recording a visit or dispatching an event.
- The package accepts redirect statuses `301`, `302`, `303`, `307`, and `308`. [RFC 9110, section 15.4](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.4)

### Query parameter forwarding

- Forwarding preserves repeated parameter names, pair order, and explicit array indexes. It re-encodes each pair as form data and appends the pairs before any fragment.
- Link owners should enable forwarding only when the destination should receive visitor-supplied values. A visitor can repeat names already in the destination URL, so the receiving application determines which values it uses.
- After appending query parameters, the resulting URL is re-parsed and verified to keep the exact same scheme, host, port, and path as the link owner's stored destination URL.

### Key generation and collision retries

- Unseeded keys are generated from the operating system CSPRNG (`getrandom`) with unbiased rejection sampling over the configured alphabet. Entropy errors fail closed rather than falling back to a weak PRNG.
- `ShortUrlStore::create` retries collisions up to `max_key_generation_attempts`, covering both pre-insert checks and database unique-constraint conflicts under concurrent writers.
- Explicit keys (`url_key`) and explicit Hashids seeds (`generate_key_using`) are deterministic. Use longer unseeded keys when links must be hard to guess.
- Encoded keys have a 255-byte limit. Generated key settings account for `~` taking three bytes after encoding. The `default_short_url` column is text to accommodate the full URL at the key limit.

### Atomic single-use claiming and cache headers

- Single-use redemption locks the parent link, samples the clock after acquiring the lock on each attempt, and checks the activation window. A conditional update sets `short_urls.redeemed_at` in the same transaction as the visit insert. The visit event runs after the transaction commits.
- Deleting visit history leaves `redeemed_at` intact. For imported single-use links with a null redemption timestamp, an existing visit blocks redemption and heals `redeemed_at` on first access. Run the bundled migrations or call `ShortUrlService::backfill_redeemed_at().await` after importing legacy rows before pruning visit history.
- Reusable links skip explicit parent-row locking and updates. The redirect handler sends `Cache-Control: private, no-store` on its own `404` responses and on successful single-use or expiring redirects.

### Visit tracking privacy and bounded input parsing

- Visit tracking and all seven metadata fields are enabled by default. Set `SHORT_URL_TRACK_VISITS=false` for newly created links or call `track_visits(false)` when building a link to leave all seven metadata columns null. Individual fields can also be disabled. Single-use redemption still sets `redeemed_at` and records a minimal visit row.
- IP addresses, browser and operating system names, and their versions are discarded if empty, longer than 255 bytes, or contain ASCII control bytes. These limits apply to built-in and custom user-agent drivers. Referers follow the same rules with a 2048-byte limit.
- `DefaultUserAgentDriver` examines at most 2048 bytes with bounded token matching.

## What your application must still do

- **Authorize link creation:** Restrict who can create or edit short URLs. A URL shortener redirects visitors to external HTTP(S) hosts chosen at creation time; add a destination host allowlist if users should not redirect to arbitrary domains.
- **Rate limit endpoints:** Apply rate-limiting middleware to link creation endpoints and, where appropriate, to the redirect route via `ShortUrlServiceProvider::with_middleware`.
- **Configure trusted proxies:** `handle_redirect` reads the client IP from Laravel's `Request::ip()`. Configure your application's trusted-proxy policy accurately if IP tracking is enabled.
- **Manage visit data retention:** Define retention and deletion policies for `short_url_visits` rows (especially when IP addresses or referer URLs are enabled). Preserve the link's redemption timestamp when pruning visits.
- **Size keys for secret links:** The default `key_length = 5` targets short public links, not unguessable capability tokens. Increase `key_length` (for example `16` or more) for links that grant private access.
