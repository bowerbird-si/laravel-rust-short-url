# laravel-rust-short-url-core

Framework-free port of the URL builder, key generator, and visit rules from
`ashallendesign/short-url`. The core prepares attributes for a storage adapter.
It provides redirect destination validation, query forwarding, access checks,
and per-field visit tracking. See [the threat model](../../design/threat-model.md)
for adapter responsibilities.

Generated keys use system entropy by default. Explicit seeds reproduce Hashids
output for the configured salt, minimum length, and alphabet.

Community package. It is not affiliated with Laravel.
