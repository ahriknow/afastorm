# 数据库后端

数据库后端由 Cargo feature 和 `Orm<DB>` 类型在编译期确定。当前支持 SQLite
（`Orm<sqlx::Sqlite>`）、PostgreSQL（`Orm<sqlx::Postgres>`）和 MySQL（`Orm<sqlx::MySql>`）。单个 `Orm` 实例不会根据连接 URL
在驱动之间切换。

```rust,ignore
use afastorm::Orm;

let sqlite = Orm::<sqlx::Sqlite>::connect("sqlite://app.db").await?;
let postgres = Orm::<sqlx::Postgres>::connect("postgres://localhost/app").await?;
let mysql = Orm::<sqlx::MySql>::connect("mysql://localhost/app").await?;
```

`Dialect` 负责生成后端对应的 SQL。新增数据库后端需要为对应 SQLx `Database` 实现
`OrmDatabase`；仅实现 `Dialect` 不会增加运行时驱动，也不会将 SQLx `Any` 用作连接路径。

Feature 选择和可选 SQLx 类型见[Cargo Features](./features.md)。
