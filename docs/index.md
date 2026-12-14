# laravel-rust-short-url

Rust port of [`ashallendesign/short-url`](https://github.com/ash-jc-allen/short-url): short URLs with database storage, redirects, visit tracking, and query forwarding for Laravel for Rust.

It validates HTTP and HTTPS destinations, generates keys from system entropy with collision retries, enforces single-use links and activation windows atomically, records configurable visit metadata (enabled by default with global and per-field switches), and ships a framework-free core crate (`laravel-rust-short-url-core`) alongside the Laravel adapter (`laravel-rust-short-url`).

| If you want to… | Read |
| --- | --- |
| Install the crate, run migrations, and serve your first redirect | [Getting started](getting-started.md) |
| Configure prefixes, connections, tracking flags, and key settings | [Configuration](configuration.md) |
| Follow end-to-end recipes for invites, campaigns, custom routes, and core use | [Cookbook](cookbook.md) |
| Map PHP classes, config keys, models, and differences to Rust | [Migrating from PHP](migrating-from-php.md) |
| Diagnose validation, redirect, database, or route errors | [Troubleshooting](troubleshooting.md) |
| Review trust boundaries, redirect safety, single-use claiming, and privacy | [Security](security.md) |

See the [README](../README.md) for the PHP parity summary and compatibility table.

Community package, not affiliated with Laravel.
