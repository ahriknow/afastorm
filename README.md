# afastorm

[English](./README.md) | [简体中文](./README_CN.md)

[![Crates.io](https://img.shields.io/crates/v/afastorm.svg)](https://crates.io/crates/afastorm)
[![Documentation](https://docs.rs/afastorm/badge.svg)](https://docs.rs/afastorm)
[![CI](https://github.com/ahriknow/afastorm/actions/workflows/ci.yml/badge.svg)](https://github.com/ahriknow/afastorm/actions/workflows/ci.yml)

**afastorm** is a framework-independent Rust ORM built on SQLx. Define models, register them once,
then use typed repositories and transactions without passing a connection pool to every operation.
It supports SQLite, PostgreSQL, and MySQL, schema migrations, soft deletion, optimistic locking, and
generated lookups.

afastorm does not depend on AFaster and contains no HTTP admin metadata or UI concerns. Framework
integrations can maintain their own presentation metadata alongside the ORM registry.

## Features

- **SQLx-backed drivers** — Native SQLite, PostgreSQL, and MySQL support, selected with Cargo features.
- **Derived models** — `#[derive(Model)]` generates model metadata and typed field helpers.
- **Typed repositories** — CRUD operations, conditions, ordering, pagination, counts, and joins.
- **Ignored model fields** — Keep application-only fields out of database mappings and SQL.
- **Schema indexes** — Register normal, unique, and composite indexes with `ModelRegistry`.
- **Generated lookups** — `#[orm(find_by)]` for field/composite lookups and `#[orm(find_json(...))]`
  for declared JSON paths.
- **Transactions** — Run multiple repository operations on the same connection.
- **Migrations** — Migration API and CLI, with reviewed SQL files and schema-snapshot-based
  generation for supported changes.
- **Data integrity** — Optional soft deletion, automatic timestamps, and optimistic version locks.
- **Compile-time backends** — `Orm<DB>` statically selects SQLite, PostgreSQL, or MySQL; URLs do not
  switch database drivers at runtime.
- **Optional SQLx types** — UUID, chrono, time, decimal, network, MAC, bit-vector, and PostgreSQL
  array/range support through Cargo features.

## Installation

SQLite is enabled by default. Add `migrate` to use the migration API and CLI:

```toml
[dependencies]
afastorm = { version = "0.0.3", features = ["migrate"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
serde_json = "1"
```

For PostgreSQL, disable default features and select the driver:

```toml
afastorm = { version = "0.0.3", default-features = false, features = [
    "derive", "postgres", "migrate"
] }
```

For MySQL:

```toml
afastorm = { version = "0.0.3", default-features = false, features = [
    "derive", "mysql", "migrate"
] }
```

For servers that require `caching_sha2_password` or `sha256_password` when no TLS connection is
configured, enable the optional `mysql-rsa` feature. Prefer TLS for application traffic.

The minimum supported Rust version is **1.94**. See [Cargo features](docs/en/src/features.md) for all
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

Derived fields are available as associated constants, for example `User::email.eq(...)`,
`User::id.asc()`, and `User::id.desc()`; the old `User::id()` form is not generated.

Models must be registered before creating their repositories. Registration does not create database
tables; use migrations to manage application schemas. `Repository::create_table()` is available for
tests and simple development workflows.

Use `#[orm(ignore)]` on application-only fields to exclude them from database columns, SQL values,
and row decoding. Ignored fields must implement `Default`; if the model also derives SQLx
`FromRow`, mark the field with `#[sqlx(skip)]` as well.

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

JSON path lookups are implemented for SQLite and PostgreSQL; MySQL supports native JSON storage but
does not currently support these generated lookups.

See the [CRUD guide](docs/en/src/crud.md) and [model guide](docs/en/src/models.md) for the full API,
operation list, and compile-time validation rules. Field-level `find_by` takes no arguments;
model-level `find_by(...)` requires one or more existing Rust field names. `find_json` is model-level
only and likewise requires a JSON field path and supported operations.

## Joins

The ORM query builder supports inner, left, and right joins without writing SQL:

```rust,ignore
let statement = orm
    .select_from("users")
    .select(afastorm::Field::new("users.email"))
    .select(afastorm::Field::new("posts.title"))
    .left_join("posts", "users.id", "posts.user_id")
    .build()?;
let rows: Vec<(String, Option<String>)> = orm.fetch_all(&statement).await?;
```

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
manual migrations for unsupported or potentially destructive changes. See the [migration guide](docs/en/src/migrations.md).

Database commands work with `sqlite://`, `postgres://`/`postgresql://`, and `mysql://` URLs. The
same `migrate`, `status`, and `rollback` commands are available for each enabled SQLx driver.

## Documentation

- [English mdBook source](docs/en/src/introduction.md)
- [简体中文文档](docs/zh/src/introduction.md)
- [Cargo features](docs/en/src/features.md)
- [Models and generated lookups](docs/en/src/models.md)
- [CRUD guide](docs/en/src/crud.md)
- [Transactions](docs/en/src/transactions.md)
- [Migrations](docs/en/src/migrations.md)
- [SQLite types](docs/en/src/sqlite.md)
- [PostgreSQL types](docs/en/src/postgres.md)
- [MySQL types](docs/en/src/mysql.md)
- [Custom dialects](docs/en/src/dialects.md)

API reference: [docs.rs/afastorm](https://docs.rs/afastorm).

## Tests

Run SQLite tests:

```sh
cargo test --no-default-features --features derive,sqlite,migrate
cargo test --no-default-features --features derive,sqlite,migrate,uuid,chrono,time
```

PostgreSQL integration tests use `AFASTORM_TEST_DATABASE_URL` and create tables and test data in the
configured database. Point it only at a dedicated test database:

```sh
cargo test --no-default-features --features derive,postgres,migrate --test orm_postgres -- --ignored
cargo test --no-default-features \
  --features derive,postgres,migrate,uuid,chrono,time \
  --test cross_backend postgres_cross_backend_orm_compatibility -- --ignored
cargo test --no-default-features \
  --features derive,postgres,migrate,uuid,chrono,time,rust_decimal,bigdecimal,ipnetwork,ipnet,mac_address,bit-vec \
  --test postgres_types postgres_roundtrips_all_supported_scalar_model_types -- --ignored
```

MySQL integration tests use `AFASTORM_MYSQL_TEST_DATABASE_URL`:

```sh
cargo test --no-default-features --features derive,mysql,migrate,mysql-rsa --test orm_mysql -- --ignored
cargo test --no-default-features \
  --features derive,mysql,migrate,mysql-rsa,uuid,chrono,time,rust_decimal,bigdecimal \
  --test mysql_types -- --ignored
cargo test --no-default-features \
  --features derive,mysql,migrate,mysql-rsa,uuid,chrono,time \
  --test cross_backend mysql_cross_backend_orm_compatibility -- --ignored
```

## License

Licensed under the [MIT License](./LICENSE).
