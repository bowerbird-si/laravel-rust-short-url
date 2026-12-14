# Migrating from PHP

This page lists each ashallendesign/short-url call and its Rust equivalent, for code moving from PHP.

| PHP | Rust |
| --- | --- |
| `Builder::toArray` | `ShortUrlMaker::to_attributes` |
| `Builder::make` | `ShortUrlMaker::make().await` |
| `ShortURL::findByKey` | `ShortUrlService::find_by_key` |
| `ShortURL::findByDestinationURL` | `ShortUrlService::find_by_destination_url` |
| `ShortURL::visits` | `ShortUrlService::visits` |
| `ShortURLVisit::shortURL` | `ShortUrlService::short_url` |
| `ShortURLVisited` | `ShortUrlVisited` |
| `route('short-url.invoke', $key)` | `laravel::url::route(handle_redirect, key)` for a URL-safe key |
| `KeyGenerator::generateKeyUsing` with a seed | `UrlKeyGenerator::generate_key_using` with `Some(seed)` |
| `ParserPhpDriver` | `DefaultUserAgentDriver` for the supported user-agent tokens |

## Core differences

- Destination and redirect validation accept only absolute HTTP and HTTPS URLs.
- Unseeded keys use system entropy. The adapter retries automatic key collisions before and during insertion. Explicit seeds preserve Hashids output.
- Applications can build test records using core builders and record types in place of Eloquent factories.
