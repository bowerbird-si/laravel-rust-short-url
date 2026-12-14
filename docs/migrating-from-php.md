# Migrating from PHP

This page lists each ashallendesign/short-url call and its Rust equivalent, for code moving from PHP.

| PHP | Rust |
| --- | --- |
| `Builder::toArray` | `ShortUrlBuilder::to_attributes` |
| `KeyGenerator::generateKeyUsing` with a seed | `UrlKeyGenerator::generate_key_using` with `Some(seed)` |
| `ParserPhpDriver` | `DefaultUserAgentDriver` for the supported user-agent tokens |

## Core differences

- Destination and redirect validation accept only absolute HTTP and HTTPS URLs.
- Unseeded keys use system entropy. Storage adapters can use the bounded retry helper when generating an unused key. Explicit seeds preserve Hashids output.
- Applications can build test records using core builders and record types in place of Eloquent factories.
