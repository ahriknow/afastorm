# afastorm

[English](./README.md) | 简体中文

[![Crates.io](https://img.shields.io/crates/v/afastorm.svg)](https://crates.io/crates/afastorm)
[![Documentation](https://docs.rs/afastorm/badge.svg)](https://docs.rs/afastorm)
[![CI](https://github.com/ahriknow/afastorm/actions/workflows/ci.yml/badge.svg)](https://github.com/ahriknow/afastorm/actions/workflows/ci.yml)

**afastorm** 是一个基于 SQLx、与 Web 框架无关的 Rust ORM。定义模型并注册一次后，即可使用
类型化 Repository 和事务；每次操作不需要重复传入连接池。支持 SQLite、PostgreSQL、数据库迁移、
软删除、乐观锁及生成式查询。

afastorm 不依赖 AFaster。它提供可选的管理端元数据供应用集成使用，但不会生成或托管管理页面。

## 特性

- **SQLx 数据库驱动** — 通过 Cargo feature 选择原生 SQLite 或 PostgreSQL 支持。
- **派生模型** — `#[derive(Model)]` 生成模型元数据和类型化字段辅助接口。
- **类型化 Repository** — CRUD、条件查询、排序、分页和计数。
- **生成式查找** — `#[orm(find_by)]` 支持字段及组合查找；`#[orm(find_json(...))]` 支持声明式
  JSON 路径查找。
- **事务** — 多个 Repository 操作可在同一连接中执行。
- **数据库迁移** — 提供迁移 API 和 CLI，可管理 SQL 迁移文件，并根据 schema 快照生成部分受支持的变更。
- **数据完整性** — 可选软删除、自动时间戳和乐观版本锁。
- **SQL 扩展** — 提供 `Dialect` trait，可通过 SQLx `Any` 接入受支持的自定义方言。
- **可选 SQLx 类型** — 通过 Cargo feature 支持 UUID、chrono、time、decimal、网络、MAC、bit-vector
  及 PostgreSQL 数组/范围类型。

## 安装

默认启用 SQLite。添加 `migrate` 可使用迁移 API 和 CLI：

```toml
[dependencies]
afastorm = { version = "0.0.1", features = ["migrate"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
serde_json = "1"
```

使用 PostgreSQL 时关闭默认 feature 并选择数据库驱动：

```toml
afastorm = { version = "0.0.1", default-features = false, features = [
    "derive", "postgres", "migrate"
] }
```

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

创建 Repository 前必须注册模型。注册不会自动创建数据库表；应用 schema 应通过迁移维护。
`Repository::create_table()` 适用于测试或简单开发场景。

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

完整 API、参数类型和编译期校验规则见 [CRUD 指南](docs/zh/src/crud.md)和[模型文档](docs/zh/src/models.md)。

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

## 文档

- [中文 mdBook 文档源文件](docs/zh/src/introduction.md)
- [English documentation](docs/src/introduction.md)
- [Cargo Features](docs/zh/src/features.md)
- [模型与生成式查找](docs/zh/src/models.md)
- [CRUD 指南](docs/zh/src/crud.md)
- [事务](docs/zh/src/transactions.md)
- [数据库迁移](docs/zh/src/migrations.md)
- [SQLite 类型](docs/zh/src/sqlite.md)
- [PostgreSQL 类型](docs/zh/src/postgres.md)
- [自定义方言](docs/zh/src/dialects.md)

API 参考：[docs.rs/afastorm](https://docs.rs/afastorm)。

## 测试

运行 SQLite 测试：

```sh
cargo test --no-default-features --features derive,sqlite,migrate
```

PostgreSQL 集成测试使用 `AFASTORM_TEST_DATABASE_URL`，并会在指定数据库中创建表和测试数据。
请仅指向专用测试数据库：

```sh
cargo test --no-default-features --features derive,postgres,migrate --test orm_postgres -- --ignored
```

## 许可证

本项目采用 [MIT License](./LICENSE)。
