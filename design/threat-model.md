# Short URL threat model

Destination URLs, stored keys, single-use state, and visit records are the
assets. Inputs cross trust boundaries at link creation, when the adapter reads
stored records, and when public requests supply query strings, IP addresses,
referers, and user agents. The adapter owns storage, HTTP responses, and the
policy that decides who can create or modify a link.

## Destination and redirect handling

Creation accepts absolute HTTP and HTTPS URLs with a host. It rejects other
schemes, protocol-relative URLs, credentials, backslashes in the authority,
and raw control bytes. HTTPS enforcement changes the leading scheme before
serialization. Builder callbacks can change attributes, so the builder
validates callback output before returning it.

The adapter must revalidate the stored destination before emitting a
`Location` header. This covers data that bypassed the builder, including
imports and direct database edits. The redirect status allowlist is `301`,
`302`, `303`, `307`, and `308`. It applies at creation, after callbacks, and on
redirect. Query forwarding preserves duplicate names, pair order, and array
indexes when it re-encodes submitted pairs as form data. It inserts the pairs
before the fragment and verifies that the scheme, host, port, and path stayed
the same. Link owners should enable forwarding only when the destination
should receive visitor-supplied parameters, including duplicates of names
already in the destination URL.

A shortener deliberately redirects to external HTTP(S) hosts. Deployments
that restrict where users can send visitors must enforce their destination
host policy at creation and again at redirect time. The core makes no
network requests.

## Keys and single-use links

Random keys use system entropy with rejection sampling. Entropy failure
returns an error. Collision checks have a finite retry budget. The adapter
must enforce a unique database constraint and handle conflicts at insertion
since a lookup can race another writer. Explicit keys and seeded Hashids
values are predictable. The default length targets short identifiers.
Applications requiring secret links need a larger key space and a policy
that limits guessing.

Form-encoded keys fit in the 255-byte key column. A tilde can take three
encoded bytes. The `default_short_url` text column holds the full URL.

Two requests can both pass a separate read and access check. The adapter
locks the single-use link inside a transaction, then samples the clock to
check its activation and expiration window. SQLite takes the writer lock
before reading the link inside the single-use transaction. PostgreSQL and
MySQL serialize claims on the parent row. A conditional update sets
`short_urls.redeemed_at` if it is null, and the claim and visit row commit
together. The visit event runs after the outer transaction commits.

Deleting visit history leaves the redemption timestamp intact. Existing
visits also block redemption of older single-use links with a null
`redeemed_at`. Backfill these links before pruning their visit history.
Reusable redirects skip explicit parent-row locking and updates. The
redirect handler sends `Cache-Control: private, no-store` on its own `404`
responses and on single-use or expiring redirects.

## Visit privacy and input size

Tracking and all seven metadata fields are enabled by default. Set
`SHORT_URL_TRACK_VISITS=false` for newly created links or call
`track_visits(false)` on an individual builder to leave all metadata columns
null. Each field has its own switch under the global tracking switch.
Single-use redemption still records a minimal visit row and sets `redeemed_at`.

IP addresses, browser and operating system names, and their versions must
fit in 255 bytes. The referer limit is 2048 bytes. Empty values and values
with ASCII controls are discarded. The limits apply to custom user-agent
driver output as well. The default driver examines at most 2048 bytes with
bounded token matching. The adapter supplies the client IP under its proxy
trust policy and manages access to, retention of, and deletion of visit
records.
