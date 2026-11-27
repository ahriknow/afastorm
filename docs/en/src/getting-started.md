# Getting Started

## Add dependencies

The default afastorm features are `derive` and `sqlite`. Enable `migrate` if you want the
migration API and CLI:

```toml
[dependencies]
afastorm = { version = "0.0.3", features = ["migrate"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
serde_json = "1"
```

For PostgreSQL, disable defaults and select the needed features:

```toml
afastorm = { version = "0.0.3", default-features = false, features = [
    "derive", "postgres", "migrate", "uuid", "chrono"
] }
```

For MySQL:

```toml
afastorm = { version = "0.0.3", default-features = false, features = [
    "derive", "mysql", "migrate"
] }
```

If the server requires `caching_sha2_password` or `sha256_password` without a TLS connection, enable
the optional `mysql-rsa` feature. Prefer TLS for application traffic.

SQLite, PostgreSQL, and MySQL features may also be enabled together. Optional Rust SQLx types require
their matching afastorm feature. See [SQLite Types](./sqlite.md), [PostgreSQL Types](./postgres.md),
and [MySQL Types](./mysql.md) for the exact mappings. The full feature list and each feature's
dependencies are in [Cargo Features](./features.md).

## Connect

`Orm::connect` chooses a built-in driver from the connection URL. SQLite:

```rust,ignore
let orm = Orm::connect("sqlite://app.db?mode=rwc").await?;
```

PostgreSQL:

```rust,ignore
let orm = Orm::connect("postgres://user:password@127.0.0.1:5432/app").await?;
```

MySQL:

```rust,ignore
let orm = Orm::connect("mysql://user:password@127.0.0.1:3306/app").await?;
```

Keep credentials outside source control; connection strings can be read from environment
variables such as `DATABASE_URL`.

## Register and use a model

```rust,ignore
use afastorm::{ModelRegistry, Orm};

let orm = Orm::connect(database_url)
    .await?
    .with_models(ModelRegistry::new().register::<User>());
let users = orm.repo::<User>()?;
```

Repositories retain the ORM handle, so operations do not take a pool parameter. Models must be
registered before calling `repo`; registration does not create tables. Use reviewed migrations
to provision the schema.

For complete examples, see [Models](./models.md), the [CRUD Guide](./crud.md), and
[Repositories and Queries](./repositories.md).

## Run tests

SQLite tests:

```sh
cargo test --no-default-features --features derive,sqlite,migrate
cargo test --no-default-features --features derive,sqlite,migrate,uuid,chrono,time
```

PostgreSQL integration tests are ignored unless explicitly selected and require a dedicated test
database. Set `AFASTORM_TEST_DATABASE_URL` and run:

```sh
cargo test --no-default-features --features derive,postgres,migrate --test orm_postgres -- --ignored
cargo test --no-default-features \
  --features derive,postgres,migrate,uuid,chrono,time \
  --test cross_backend postgres_cross_backend_orm_compatibility -- --ignored
cargo test --no-default-features \
  --features derive,postgres,migrate,uuid,chrono,time,rust_decimal,bigdecimal,ipnetwork,ipnet,mac_address,bit-vec \
  --test postgres_types postgres_roundtrips_all_supported_scalar_model_types -- --ignored
```

MySQL integration tests require `AFASTORM_MYSQL_TEST_DATABASE_URL`:

```sh
cargo test --no-default-features --features derive,mysql,migrate,mysql-rsa --test orm_mysql -- --ignored
cargo test --no-default-features \
  --features derive,mysql,migrate,mysql-rsa,uuid,chrono,time,rust_decimal,bigdecimal \
  --test mysql_types -- --ignored
cargo test --no-default-features \
  --features derive,mysql,migrate,mysql-rsa,uuid,chrono,time \
  --test cross_backend mysql_cross_backend_orm_compatibility -- --ignored
```

These tests create tables and migration records in the configured database. Never point them at a
production or shared database.
