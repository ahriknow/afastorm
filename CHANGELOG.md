# Changelog

Notable changes to afastorm are documented here. This project follows
[Semantic Versioning](https://semver.org/).

## [0.0.1] - 2026-11-05

### Added

- Initial release of the framework-independent, SQLx-based ORM.
- SQLite and PostgreSQL drivers, selected through Cargo features.
- `#[derive(Model)]` support, explicit model registration, schema metadata, and typed field
  conditions.
- Repository APIs for inserts, updates, saves, lookups, filtering, ordering, pagination, counts,
  soft deletion, restoration, and physical deletion.
- Generated field/composite `find_by` methods and declared-path `find_json` queries.
- Transaction APIs for running multiple repository operations on one connection.
- Migration API and CLI for applying, inspecting, and rolling back SQL migrations.
- Schema-snapshot migration generation for supported schema changes.
- Automatic timestamp fields, soft deletion, and optimistic version locking.
- Optional SQLx-compatible model types, including UUID, chrono, time, decimal, network, MAC, and
  bit-vector support.
- PostgreSQL array and range wrappers.
- A `Dialect` trait for custom dialect integrations through SQLx `Any`.
- Optional admin metadata for model and field labels and capabilities.
- English and Simplified Chinese guides, plus SQLite and PostgreSQL type references.

### Notes

- The admin metadata is intended for application integrations; afastorm does not include or serve
  an admin UI and does not enforce authorization.
- Migration generation intentionally supports a limited set of schema changes. Review generated
  migrations and use manual SQL for unsupported or potentially destructive changes.
- Arbitrary custom Rust/SQLx model field codecs and PostgreSQL user-defined enum/composite fields
  are not supported by the derive macro.
