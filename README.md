# afastorm

[English](./README.md) | [简体中文](./README_CN.md)

[![Crates.io](https://img.shields.io/crates/v/afastorm.svg)](https://crates.io/crates/afastorm)
[![Documentation](https://docs.rs/afastorm/badge.svg)](https://docs.rs/afastorm)
[![CI](https://github.com/ahriknow/afastorm/actions/workflows/ci.yml/badge.svg)](https://github.com/ahriknow/afastorm/actions/workflows/ci.yml)

**afastorm** is a framework-independent Rust ORM built on SQLx. Define models, register them once,
then use typed repositories and transactions without passing a connection pool to every operation.
It supports SQLite and PostgreSQL, schema migrations, soft deletion, optimistic locking, and
generated lookups.

afastorm does not depend on AFaster. It exposes optional admin metadata for application
integrations, but does not generate or serve an admin UI.

## Features

- **SQLx-backed drivers** — Native SQLite and PostgreSQL support, selected with Cargo features.
- **Derived models** — `#[derive(Model)]` generates model metadata and typed field helpers.
- **Typed repositories** — CRUD operations, conditions, ordering, pagination, and counts.
- **Generated lookups** — `#[orm(find_by)]` for field/composite lookups and `#[orm(find_json(...))]`
  for declared JSON paths.
- **Transactions** — Run multiple repository operations on the same connection.
- **Migrations** — Migration API and CLI, with reviewed SQL files and schema-snapshot-based
  generation for supported changes.
- **Data integrity** — Optional soft deletion, automatic timestamps, and optimistic version locks.
- **Extensible SQL** — A `Dialect` trait for custom dialects supported by SQLx `Any`.
- **Optional SQLx types** — UUID, chrono, time, decimal, network, MAC, bit-vector, and PostgreSQL
  array/range support through Cargo features.

## Installation

SQLite is enabled by default. Add `migrate` to use the migration API and CLI:

```toml
[dependencies]
afastorm = { version = "0.0.1", features = ["migrate"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
serde_json = "1"
```

For PostgreSQL, disable default features and select the driver:

```toml
afastorm = { version = "0.0.1", default-features = false, features = [
    "derive", "postgres", "migrate"
] }
```

The minimum supported Rust version is **1.94**. See [Cargo features](docs/src/features.md) for all
features and [backend type guides](#documentation) for database-specific type mappings.

## Quick start

```rust,ignore
use afastorm::{Model, ModelRegistry, Orm};

#[derive(Debug, Model)]
#[orm(table = "users")]
struct User {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(unique)]
    email: String,
}

#[tokio::main]
async fn main() -> afastorm::Result<()> {
    let orm = Orm::connect("sqlite://app.db?mode=rwc")
        .await?
        .with_models(ModelRegistry::new().register::<User>());

    let users = orm.repo::<User>()?;
    let mut user = User {
        id: None,
        email: "ada@example.com".to_owned(),
    };
    users.insert(&mut user).await?;

    let saved_user = users.find_by_id(user.id.expect("generated ID")).await?;
    assert_eq!(saved_user.map(|user| user.email), Some("ada@example.com".to_owned()));
    Ok(())
}
```

Models must be registered before creating their repositories. Registration does not create database
tables; use migrations to manage application schemas. `Repository::create_table()` is available for
tests and simple development workflows.

## Generated lookups

Mark fields or declare composite fields with `find_by`; generated methods are available through a
model-specific extension trait:

```rust,ignore
#[derive(Model)]
#[orm(find_by(tenant_id, username))]
struct Account {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    tenant_id: i64,
    username: String,
}

use AccountFindBy as _;

let account = accounts
    .find_by_tenant_id_username(7, "ada".to_owned())
    .await?;
```

Declare fixed JSON paths and operations with `find_json`:

```rust,ignore
#[derive(Model)]
#[orm(find_json(profile.settings.theme, eq, string_match))]
struct AccountProfile {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    profile: serde_json::Value,
}

use AccountProfileFindJson as _;
use serde_json::json;

let account = profiles
    .find_json_eq_profile_settings_theme(json!("dark"))
    .await?;
```

See the [CRUD guide](docs/src/crud.md) and [model guide](docs/src/models.md) for the full API,
operation list, and compile-time validation rules.

## Migrations

Enable the `migrate` feature to use the CLI. Create migration templates:

```sh
cargo run --no-default-features --features derive,sqlite,migrate --bin afastorm -- \
  --dir migrations makemigrations create_users
```

Apply migrations:

```sh
cargo run --no-default-features --features derive,sqlite,migrate --bin afastorm -- \
  --database-url 'sqlite://app.db?mode=rwc' --dir migrations migrate
```

The CLI accepts `--database-url` or `DATABASE_URL`; it does not load application configuration
files. Schema-diff generation supports a limited set of changes, so inspect generated SQL and use
manual migrations for unsupported or potentially destructive changes. See the [migration guide](docs/src/migrations.md).

## Documentation

- [English mdBook source](docs/src/introduction.md)
- [简体中文文档](docs/zh/src/introduction.md)
- [Cargo features](docs/src/features.md)
- [Models and generated lookups](docs/src/models.md)
- [CRUD guide](docs/src/crud.md)
- [Transactions](docs/src/transactions.md)
- [Migrations](docs/src/migrations.md)
- [SQLite types](docs/src/sqlite.md)
- [PostgreSQL types](docs/src/postgres.md)
- [Custom dialects](docs/src/dialects.md)

API reference: [docs.rs/afastorm](https://docs.rs/afastorm).

## Tests

Run SQLite tests:

```sh
cargo test --no-default-features --features derive,sqlite,migrate
```

PostgreSQL integration tests use `AFASTORM_TEST_DATABASE_URL` and create tables and test data in the
configured database. Point it only at a dedicated test database:

```sh
cargo test --no-default-features --features derive,postgres,migrate --test orm_postgres -- --ignored
```

## License

Licensed under the [MIT License](./LICENSE).
