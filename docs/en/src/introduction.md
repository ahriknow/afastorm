# afastorm

`afastorm` is a framework-independent Rust ORM built on SQLx. It provides model metadata,
repository operations, migrations, and transaction support without requiring callers to pass a
connection pool to every operation.

## Features

- SQLite, PostgreSQL, and MySQL drivers, selected with Cargo features.
- Derive-based model metadata and an explicit model registry.
- Typed repositories for CRUD operations and filtered queries.
- Soft deletion and optimistic version locking.
- Model operations inside explicit SQLx transactions.
- Migration generation and execution APIs, plus a command-line tool.
- Compile-time backend selection through `Orm<DB>`; SQLite, PostgreSQL, and MySQL use native SQLx drivers.

The crate does not depend on AFaster. HTTP administration interfaces and framework integration
belong in application crates.

## Documentation

- [Getting Started](./getting-started.md)
- [Cargo Features](./features.md)
- [Models](./models.md)
- [SQLite Types](./sqlite.md)
- [PostgreSQL Types](./postgres.md)
- [Repositories and Queries](./repositories.md)
- [Transactions](./transactions.md)
- [Migrations](./migrations.md)
- [CRUD Guide](./crud.md)
- [Custom Dialects](./dialects.md)
