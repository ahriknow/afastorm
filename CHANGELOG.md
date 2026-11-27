# Changelog

Notable changes to afastorm are documented here. This project follows
[Semantic Versioning](https://semver.org/).

## [0.0.3] - 2026-11-27

- Added model and field `#[orm(index)]` declarations with compile-time Rust field validation and
  ORM-generated index metadata.
- Added composite unique indexes through a model-level `unique` modifier.

## [0.0.2] - 2026-11-23

- Added native SQLx MySQL support with `mysql` and `MysqlDialect`.
- Added MySQL migration, CLI, CRUD, transaction, JSON, and scalar type integration tests.
- Added `#[orm(ignore)]` for application-only model fields; ignored fields must implement `Default`.
- Added compile-time validation coverage for `find_by`, `find_json`, and ignored-field attributes.
- Expanded cross-backend ORM tests for generated lookups, ignored fields, indexes, joins, conditions,
  pagination, and transaction behavior.
- Added `is_false()` to boolean field conditions.
- Exposed the opt-in `mysql-rsa` Cargo feature for MySQL authentication without TLS.
- Set MySQL decimal columns to `DECIMAL(65, 30)` to preserve fractional values.
- Documented ORM joins, ignored fields, finder constraints, and registry indexes in English and
  Simplified Chinese guides.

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
- English and Simplified Chinese guides, plus SQLite and PostgreSQL type references.

### Notes

- HTTP administration metadata, rendering, and authorization are intentionally outside afastorm;
  framework-specific integrations should own those concerns.
- Migration generation intentionally supports a limited set of schema changes. Review generated
  migrations and use manual SQL for unsupported or potentially destructive changes.
- Arbitrary custom Rust/SQLx model field codecs and PostgreSQL user-defined enum/composite fields
  are not supported by the derive macro.
