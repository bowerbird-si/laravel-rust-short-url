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
imports and direct database edits. Query forwarding encodes submitted pairs
as form data, inserts them before the fragment, and verifies that the scheme,
host, port, and path stayed the same. Raw controls cannot enter the header
through destination validation or query forwarding. The adapter should
forward queries only for links whose destination should receive them.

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

Access checks compare the visit count and activation window with the
current time. The adapter must claim a single-use link atomically with a
transaction or conditional write before issuing the redirect. Two requests
can both pass a separate read and access check. Single-use accounting still
applies when collection of visit details is disabled. SQLite acquires its
writer lock before reading the link. PostgreSQL and MySQL lock the link
until the visit commits. The visit event is dispatched after the outer
transaction commits. Redirects for single-use or expiring links send
`Cache-Control: private, no-store` so clients request access again.

## Visit privacy and input size

The core includes an IP only when both visit tracking and IP tracking are
enabled. Each other field has its own switch under the visit tracking
switch. The referer is discarded if it exceeds 2048 bytes or contains control
characters. The default user-agent driver examines at most 2048 bytes with
bounded token matching. Custom drivers are trusted application code.
The adapter supplies the client IP under its proxy trust policy and manages
access to, retention of, and deletion of visit records.
