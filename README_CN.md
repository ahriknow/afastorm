# afastorm

[English](./README.md) | 简体中文

[![Crates.io](https://img.shields.io/crates/v/afastorm.svg)](https://crates.io/crates/afastorm)
[![Documentation](https://docs.rs/afastorm/badge.svg)](https://docs.rs/afastorm)
[![CI](https://github.com/ahriknow/afastorm/actions/workflows/ci.yml/badge.svg)](https://github.com/ahriknow/afastorm/actions/workflows/ci.yml)

**afastorm** 是一个基于 SQLx、与 Web 框架无关的 Rust ORM。定义模型并注册一次后，即可使用
类型化 Repository 和事务；每次操作不需要重复传入连接池。支持 SQLite、PostgreSQL、MySQL、数据库迁移、
软删除、乐观锁及生成式查询。

afastorm 不依赖 AFaster，也不包含 HTTP 管理端元数据或页面逻辑。框架集成可在 ORM registry
之外独立维护展示元数据。

## 特性

- **SQLx 数据库驱动** — 通过 Cargo feature 选择原生 SQLite、PostgreSQL 或 MySQL 支持。
- **派生模型** — `#[derive(Model)]` 生成模型元数据和类型化字段辅助接口。
- **类型化 Repository** — CRUD、条件查询、排序、分页、计数和 JOIN 查询。
- **忽略模型字段** — 将仅供应用使用的字段排除在数据库映射和 SQL 之外。
- **数据库索引** — 通过 `ModelRegistry` 注册普通、唯一和联合索引。
- **生成式查找** — `#[orm(find_by)]` 支持字段及组合查找；`#[orm(find_json(...))]` 支持声明式
  JSON 路径查找。
- **事务** — 多个 Repository 操作可在同一连接中执行。
- **数据库迁移** — 提供迁移 API 和 CLI，可管理 SQL 迁移文件，并根据 schema 快照生成部分受支持的变更。
- **数据完整性** — 可选软删除、自动时间戳和乐观版本锁。
- **编译期数据库后端** — `Orm<DB>` 静态选择 SQLite、PostgreSQL 或 MySQL，不会按 URL 在运行时切换驱动。
- **可选 SQLx 类型** — 通过 Cargo feature 支持 UUID、chrono、time、decimal、网络、MAC、bit-vector
  及 PostgreSQL 数组/范围类型。

## 安装

默认启用 SQLite。添加 `migrate` 可使用迁移 API 和 CLI：

```toml
[dependencies]
afastorm = { version = "0.0.3", features = ["migrate"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
serde_json = "1"
```

使用 PostgreSQL 时关闭默认 feature 并选择数据库驱动：

```toml
afastorm = { version = "0.0.3", default-features = false, features = [
    "derive", "postgres", "migrate"
] }
```

使用 MySQL：

```toml
afastorm = { version = "0.0.3", default-features = false, features = [
    "derive", "mysql", "migrate"
] }
```

如果服务器要求 `caching_sha2_password` 或 `sha256_password` 且未配置 TLS 连接，可启用可选的
`mysql-rsa` feature。应用通信仍建议使用 TLS。

最低支持 Rust 版本为 **1.94**。完整 feature 列表见 [Cargo Features](docs/zh/src/features.md)，
数据库字段映射见下方[文档](#文档)。

## 快速开始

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

派生字段代理为关联常量，例如 `User::email.eq(...)`、`User::id.asc()` 和 `User::id.desc()`；
旧的 `User::id()` 函数形式不会生成。

创建 Repository 前必须注册模型。注册不会自动创建数据库表；应用 schema 应通过迁移维护。
`Repository::create_table()` 适用于测试或简单开发场景。

对仅供应用使用的字段添加 `#[orm(ignore)]`，即可将其排除在数据库列、SQL 值和行解码之外。
被忽略字段必须实现 `Default`；如果模型同时派生 SQLx `FromRow`，还需为该字段添加
`#[sqlx(skip)]`。

## 生成式查找

通过 `find_by` 标记字段，或声明组合字段。生成的方法由模型专属扩展 trait 提供：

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

使用 `find_json` 声明固定 JSON 路径和操作：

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

JSON 路径查找目前支持 SQLite 和 PostgreSQL；MySQL 支持原生 JSON 存储，但暂不支持这些生成式查找。

完整 API、参数类型和编译期校验规则见 [CRUD 指南](docs/zh/src/crud.md)和[模型文档](docs/zh/src/models.md)。
字段级 `find_by` 不接受参数；模型级 `find_by(...)` 必须指定一个或多个已存在的 Rust 字段名。
`find_json` 仅支持模型级声明，且必须指定 JSON 字段路径及可用操作。

## JOIN 查询

ORM 查询构造器支持内连接、左连接和右连接，无需编写原始 SQL：

```rust,ignore
let statement = orm
    .select_from("users")
    .select(afastorm::Field::new("users.email"))
    .select(afastorm::Field::new("posts.title"))
    .left_join("posts", "users.id", "posts.user_id")
    .build()?;
let rows: Vec<(String, Option<String>)> = orm.fetch_all(&statement).await?;
```

## 数据库迁移

启用 `migrate` feature 后可使用 CLI 创建迁移模板：

```sh
cargo run --no-default-features --features derive,sqlite,migrate --bin afastorm -- \
  --dir migrations makemigrations create_users
```

执行迁移：

```sh
cargo run --no-default-features --features derive,sqlite,migrate --bin afastorm -- \
  --database-url 'sqlite://app.db?mode=rwc' --dir migrations migrate
```

CLI 支持 `--database-url` 或 `DATABASE_URL`，不会加载应用配置文件。schema 差异生成仅支持有限
范围，应用前请审查生成的 SQL；不支持或可能造成破坏的变更应手动编写迁移。详情见
[数据库迁移文档](docs/zh/src/migrations.md)。

数据库迁移命令支持 `sqlite://`、`postgres://`/`postgresql://` 和 `mysql://` URL；启用对应
驱动 feature 后，`migrate`、`status` 和 `rollback` 均可用于目标数据库。

## 文档

- [中文 mdBook 文档源文件](docs/zh/src/introduction.md)
- [English documentation](docs/en/src/introduction.md)
- [Cargo Features](docs/zh/src/features.md)
- [模型与生成式查找](docs/zh/src/models.md)
- [CRUD 指南](docs/zh/src/crud.md)
- [事务](docs/zh/src/transactions.md)
- [数据库迁移](docs/zh/src/migrations.md)
- [SQLite 类型](docs/zh/src/sqlite.md)
- [PostgreSQL 类型](docs/zh/src/postgres.md)
- [MySQL 类型](docs/zh/src/mysql.md)
- [自定义方言](docs/zh/src/dialects.md)

API 参考：[docs.rs/afastorm](https://docs.rs/afastorm)。

## 测试

运行 SQLite 测试：

```sh
cargo test --no-default-features --features derive,sqlite,migrate
cargo test --no-default-features --features derive,sqlite,migrate,uuid,chrono,time
```

PostgreSQL 集成测试使用 `AFASTORM_TEST_DATABASE_URL`，并会在指定数据库中创建表和测试数据。
请仅指向专用测试数据库：

```sh
cargo test --no-default-features --features derive,postgres,migrate --test orm_postgres -- --ignored
cargo test --no-default-features \
  --features derive,postgres,migrate,uuid,chrono,time \
  --test cross_backend postgres_cross_backend_orm_compatibility -- --ignored
cargo test --no-default-features \
  --features derive,postgres,migrate,uuid,chrono,time,rust_decimal,bigdecimal,ipnetwork,ipnet,mac_address,bit-vec \
  --test postgres_types postgres_roundtrips_all_supported_scalar_model_types -- --ignored
```

MySQL 集成测试使用 `AFASTORM_MYSQL_TEST_DATABASE_URL`：

```sh
cargo test --no-default-features --features derive,mysql,migrate,mysql-rsa --test orm_mysql -- --ignored
cargo test --no-default-features \
  --features derive,mysql,migrate,mysql-rsa,uuid,chrono,time,rust_decimal,bigdecimal \
  --test mysql_types -- --ignored
cargo test --no-default-features \
  --features derive,mysql,migrate,mysql-rsa,uuid,chrono,time \
  --test cross_backend mysql_cross_backend_orm_compatibility -- --ignored
```

## 许可证

本项目采用 [MIT License](./LICENSE)。
