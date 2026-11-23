# Database Backends

The database backend is selected at compile time through Cargo features and the `Orm<DB>` type.
The supported backends are SQLite (`Orm<sqlx::Sqlite>`), PostgreSQL
(`Orm<sqlx::Postgres>`), and MySQL (`Orm<sqlx::MySql>`). A single `Orm` instance never switches
drivers based on a connection URL.

```rust,ignore
use afastorm::Orm;

let sqlite = Orm::<sqlx::Sqlite>::connect("sqlite://app.db").await?;
let postgres = Orm::<sqlx::Postgres>::connect("postgres://localhost/app").await?;
let mysql = Orm::<sqlx::MySql>::connect("mysql://localhost/app").await?;
```

`Dialect` provides backend-specific SQL rendering. Adding another backend requires implementing
`OrmDatabase` for its SQLx `Database` type; implementing `Dialect` alone does not add a runtime
driver or make SQLx `Any` part of the connection path.

Feature selection and optional SQLx type support are described in [Cargo Features](./features.md).
