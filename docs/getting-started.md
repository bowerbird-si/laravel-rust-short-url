# Getting started

Install `laravel-rust-short-url`, register the service provider, run the bundled migrations, and create your first redirect link in a Laravel for Rust 0.3 application.

## Prerequisites

- Rust 1.99 or newer (edition 2024).
- A `laravel-rust` 0.3 application with PostgreSQL, MySQL, or SQLite configured.

## Installation

`laravel-rust-short-url` enables the `postgres` database feature by default because `laravel-rust` 0.3 requires a database driver feature at compile time.

For PostgreSQL:

```shellscript
cargo add --git https://github.com/bowerbird-si/laravel-rust-short-url laravel-rust-short-url
```

For SQLite or MySQL, disable default features and enable your driver feature:

```toml
[dependencies]
laravel-rust = { version = "0.3", default-features = false, features = ["database-sqlite"] }
laravel-rust-short-url = { git = "https://github.com/bowerbird-si/laravel-rust-short-url", default-features = false, features = ["sqlite"] }
```

To use only the framework-free validation, key generation, query forwarding, and User-Agent parsing logic without Laravel for Rust:

```shellscript
cargo add --git https://github.com/bowerbird-si/laravel-rust-short-url laravel-rust-short-url-core
```

## Register the provider and migrate

Add `ShortUrlServiceProvider` to your application. By default it loads `SHORT_URL_*` environment variables, registers the bundled `short_urls` and `short_url_visits` migrations, mounts `GET /short/{shortURLKey}`, and registers `ShortUrlService`, `ShortUrlStore`, and `ShortUrlResolver` in the container.

```rust
use laravel::foundation::Application;
use laravel_rust_short_url::ShortUrlServiceProvider;

fn configure_app() -> laravel::foundation::ApplicationBuilder {
    Application::configure().with_providers(|providers| {
        providers.add(ShortUrlServiceProvider::new());
    })
}
```

Run your application's `migrate` command to create the `short_urls` and `short_url_visits` tables.

## Create and visit a short URL

Resolve `ShortUrlService` from the container inside a route handler, command, or job, build a link, and return its `default_short_url`:

```rust
use laravel::container;
use laravel_rust_short_url::{ShortUrl, ShortUrlService, Timestamp};

pub async fn create_link(expires_at: Timestamp) -> laravel::Result<ShortUrl> {
    let short_urls = container::resolve::<ShortUrlService>().await?;
    let link = short_urls
        .builder()?
        .destination_url("https://example.com/guide")
        .single_use(true)
        .deactivate_at(expires_at)
        .forward_query_params(true)
        .track_visits(true)
        .track_ip_address(false)
        .make()
        .await?;
    Ok(link)
}
```

When a visitor requests `GET /short/<url_key>`, `handle_redirect` verifies the activation window and single-use state, records a row in `short_url_visits`, dispatches `ShortUrlVisited` after the database transaction commits, and returns an HTTP redirect to the validated destination URL.

## Next

- Read [Configuration](configuration.md) to adjust prefixes, tracking defaults, and custom drivers.
- Read the [Cookbook](cookbook.md) for complete recipes including events, custom routes, and core-only usage.
- Read [Security](security.md) before exposing link creation or visit logs to end users.
