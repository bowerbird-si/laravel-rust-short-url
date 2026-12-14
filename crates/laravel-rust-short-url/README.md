# laravel-rust-short-url

Rust port of [`ashallendesign/short-url`](https://github.com/ash-jc-allen/short-url) for Laravel for Rust.
It creates short URLs, stores visits, and serves redirects with optional query forwarding.

Enable the `sqlite`, `postgres`, or `mysql` feature, register `ShortUrlServiceProvider`, and run the
application's migrations. Resolve `ShortUrlService` from the Laravel container to create links.

See the [quick start and guide](https://github.com/bowerbird-si/laravel-rust-short-url#quick-start).

Community package, not affiliated with Laravel.
