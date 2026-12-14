# PHP parity conformance suite

This directory holds the pinned PHP oracle for `ashallendesign/short-url` v8.6.0
(`22f4df630f3bb47ada8ba608455afeac849f7fb7`).

- `php/`: Composer project pinning `ashallendesign/short-url` `8.6.0` and `laravel/framework` via `composer.lock`, plus `generate.php`.
- `cases/`: Deterministic JSON input scenarios using synthetic `example.com` / `example.test` URLs and RFC 5737 / RFC 3849 documentation IP ranges.
- `fixtures/`: Generated outputs from PHP, committed with provenance in `fixtures/manifest.json`. Never edit by hand.

## Fixture count rule

`[fixtures] count` in `parity.toml` equals `total_cases` in `conformance/fixtures/manifest.json`: the sum of:
- `cases` in `config-defaults.json`,
- `cases` in `config-validation.json`,
- `prefix_cases`, `hashids_seed_cases`, and `builder_cases` in `builder.json`, and
- `redirect_cases` and `user_agent_cases` in `resolver-and-redirect.json`.

## Regenerating

```sh
scripts/kit parity regenerate
scripts/kit parity check
```
