# 快速开始

## 添加依赖

默认启用 `derive` 和 `sqlite`。需要迁移 API 或 CLI 时添加 `migrate`：

```toml
[dependencies]
afastorm = { version = "0.0.2", features = ["migrate"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
serde_json = "1"
```

使用 PostgreSQL 时关闭默认 feature 并选择所需功能：

```toml
afastorm = { version = "0.0.2", default-features = false, features = [
    "derive", "postgres", "migrate", "uuid", "chrono"
] }
```

使用 MySQL 时关闭默认 feature 并选择所需功能：

```toml
afastorm = { version = "0.0.2", default-features = false, features = [
    "derive", "mysql", "migrate"
] }
```

如果服务器要求 `caching_sha2_password` 或 `sha256_password` 且未配置 TLS 连接，可启用可选的
`mysql-rsa` feature。应用通信仍建议使用 TLS。

更多 feature 及其依赖见 [Cargo Features](./features.md)。字段类型的准确映射见
[SQLite 类型](./sqlite.md)、[PostgreSQL 类型](./postgres.md)和[MySQL 类型](./mysql.md)。
SQLite、PostgreSQL 和 MySQL feature 可以同时启用；可选 Rust 类型需启用对应的 afastorm feature。

## 连接数据库

SQLite：

```rust,ignore
let orm = Orm::connect("sqlite://app.db?mode=rwc").await?;
```

PostgreSQL：

```rust,ignore
let orm = Orm::connect("postgres://user:password@localhost/app").await?;
```

MySQL：

```rust,ignore
let orm = Orm::connect("mysql://user:password@127.0.0.1:3306/app").await?;
```

请将凭据保存在环境变量或密钥管理系统中，不要提交到版本控制。连接字符串可从
`DATABASE_URL` 等环境变量读取。

## 注册模型并使用 Repository

```rust,ignore
use afastorm::{ModelRegistry, Orm};

let orm = Orm::connect(database_url)
    .await?
    .with_models(ModelRegistry::new().register::<User>());
let users = orm.repo::<User>()?;
```

创建 Repository 前必须注册对应模型。注册不会自动创建表；生产环境建议使用经过审查的迁移。
完整示例见[模型](./models.md)、[CRUD 指南](./crud.md)和
[Repository 与查询](./repositories.md)。

## 运行测试

SQLite 测试：

```sh
cargo test --no-default-features --features derive,sqlite,migrate
cargo test --no-default-features --features derive,sqlite,migrate,uuid,chrono,time
```

PostgreSQL 集成测试需要指向专用测试数据库的 `AFASTORM_TEST_DATABASE_URL`：

```sh
cargo test --no-default-features --features derive,postgres,migrate --test orm_postgres -- --ignored
cargo test --no-default-features \
  --features derive,postgres,migrate,uuid,chrono,time \
  --test cross_backend postgres_cross_backend_orm_compatibility -- --ignored
cargo test --no-default-features \
  --features derive,postgres,migrate,uuid,chrono,time,rust_decimal,bigdecimal,ipnetwork,ipnet,mac_address,bit-vec \
  --test postgres_types postgres_roundtrips_all_supported_scalar_model_types -- --ignored
```

MySQL 集成测试需要 `AFASTORM_MYSQL_TEST_DATABASE_URL`：

```sh
cargo test --no-default-features --features derive,mysql,migrate,mysql-rsa --test orm_mysql -- --ignored
cargo test --no-default-features \
  --features derive,mysql,migrate,mysql-rsa,uuid,chrono,time,rust_decimal,bigdecimal \
  --test mysql_types -- --ignored
cargo test --no-default-features \
  --features derive,mysql,migrate,mysql-rsa,uuid,chrono,time \
  --test cross_backend mysql_cross_backend_orm_compatibility -- --ignored
```

这些测试会创建表并写入测试数据，绝不要将生产或共享数据库配置为测试目标。
