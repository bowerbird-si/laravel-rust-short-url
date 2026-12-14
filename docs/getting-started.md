# Getting started

This page shows how to add laravel-rust-short-url to a project and where to go from there.

Add the crate:

```toml
[dependencies]
laravel-rust-short-url = { git = "https://github.com/bowerbird-si/laravel-rust-short-url", features = ["sqlite"] }
```

Then follow the quick start in the [README](https://github.com/bowerbird-si/laravel-rust-short-url#quick-start).

## Database and routes

Enable `sqlite`, `postgres`, or `mysql` on the adapter for your application's database driver.
Laravel for Rust 0.3 requires at least one driver feature when building the database layer.
See [laravel/rust-framework#419](https://github.com/laravel/rust-framework/pull/419).

Run your application's `migrate` command after registering `ShortUrlServiceProvider`. With
`SHORT_URL_CONNECTION=links`, run `migrate --database=links` to install the tables on that named
connection. Set `SHORT_URL_MIGRATIONS=false` or call `without_migrations()` to manage migration
registration yourself.

The handler mounts at `/short/{shortURLKey}` by default. Set `SHORT_URL_PREFIX=/s` to use
`/s/{shortURLKey}`, or set it to `/` or `none` to route from the root. Laravel treats a blank
environment value as unset. To mount a route yourself, set `SHORT_URL_DISABLE_DEFAULT_ROUTE=true`
and register `handle_redirect` on a route with `shortURLKey` as its final path parameter.

Use `with_middleware` to attach Laravel middleware when registering the provider.
