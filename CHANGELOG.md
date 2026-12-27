# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.4.0] - 2026-12-27

Requires `laravel-rust` 0.7 (was 0.5).

### Changed

- **Breaking:** requires `laravel-rust` 0.7 (was 0.5).

### Migration from 0.3
Update your dependencies in `Cargo.toml`.
Before:

```toml
[dependencies]
laravel-rust = { version = "0.5", default-features = false, features = ["database-sqlite"] }
laravel-rust-short-url = { version = "0.3", default-features = false, features = ["sqlite"] }
```

After:

```toml
[dependencies]
laravel-rust = { version = "0.7", default-features = false, features = ["database-sqlite"] }
laravel-rust-short-url = { version = "0.4", default-features = false, features = ["sqlite"] }
```

If you use only `laravel-rust-short-url-core`, update it to `"0.4"`. The core crate remains independent of Laravel.

## [0.3.0] - 2026-12-23

Requires `laravel-rust` 0.5 (was 0.4).

### Changed

- **Breaking:** requires `laravel-rust` 0.5 (was 0.4).

### Added

- A Discord community badge, a "Questions and help" contact in the issue chooser and `SUPPORT.md`.

### Fixed

- The install commands and requirement lines in the README and the guides name the current versions.

### Migration from 0.2

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
laravel-rust = { version = "0.4", default-features = false, features = ["database-sqlite"] }
laravel-rust-short-url = { version = "0.2", default-features = false, features = ["sqlite"] }
```

After:

```toml
[dependencies]
laravel-rust = { version = "0.5", default-features = false, features = ["database-sqlite"] }
laravel-rust-short-url = { version = "0.3", default-features = false, features = ["sqlite"] }
```

If you use only `laravel-rust-short-url-core`, update it to `"0.3"`. The core crate remains independent of Laravel.

## [0.2.0] - 2026-12-17

Requires `laravel-rust` 0.4 (was 0.3).

### Changed

- **Breaking:** requires `laravel-rust` 0.4 (was 0.3).

### Migration from 0.1

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
laravel-rust = "0.3"
laravel-rust-short-url = "0.1"
```

After:

```toml
[dependencies]
laravel-rust = "0.4"
laravel-rust-short-url = "0.2"
```

If you use only `laravel-rust-short-url-core`, update it to `"0.2"`. The core crate remains independent of Laravel.

## [0.1.0] - 2026-12-14

Requires `laravel-rust` 0.3.

### Added

- `laravel-rust-short-url-core`: framework-free destination URL validation (HTTP/HTTPS only), CSPRNG key generation with collision retries, deterministic Hashids seeding, safe query parameter forwarding with fragment preservation, visit tracking attribute builder with schema bounds, and bounded User-Agent parsing.
- `laravel-rust-short-url`: Laravel for Rust 0.3 adapter with `ShortUrlServiceProvider`, `ShortUrlSettings` environment configuration, `ShortUrlService` and `ShortUrlMaker` fluent API, `ShortUrlStore` and `ShortUrlResolver` with durable atomic single-use redemption (`redeemed_at`) and legacy backfill support, `ShortUrlVisited` after-commit event, `handle_redirect` route handler with `Cache-Control: private, no-store` on 404s and single-use/expiring redirects, and three bundled database migrations (`short_urls`, `short_url_visits`, and `redeemed_at` backfill).
- PHP parity oracle and 85 deterministic fixtures generated from `ashallendesign/short-url` v8.6.0 (`22f4df630f3bb47ada8ba608455afeac849f7fb7`), threat model (`design/threat-model.md`), four libFuzzer targets with seed corpora, and full documentation in `docs/`.
