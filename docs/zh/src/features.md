# Cargo Features

afastorm 通过 Cargo features 选择数据库驱动、派生宏、迁移功能和可选 SQLx 类型。以下列表与
crate 的 `Cargo.toml` 保持一致。

## 默认功能

默认启用：

```text
derive
sqlite
```

仅使用 PostgreSQL 时，关闭默认功能并启用 `postgres`。设置
`default-features = false` 后，需要显式启用应用所需的所有功能。

## 功能列表

| Feature | 默认 | 功能与说明 |
|---|---:|---|
| `derive` | 是 | 启用 `#[derive(Model)]`，依赖 `afastorm-derive`；手动实现 `Model` 时可关闭。 |
| `sqlite` | 是 | 启用 SQLx SQLite 驱动，识别 `sqlite:` URL。 |
| `postgres` | 否 | 启用 SQLx PostgreSQL 驱动，识别 `postgres://` 和 `postgresql://` URL。 |
| `mysql` | 否 | 启用 SQLx MySQL 驱动，识别 `mysql://` URL。 |
| `mysql-rsa` | 否 | 启用 SQLx MySQL RSA 身份验证；不使用 TLS 且服务器要求 `caching_sha2_password` 或 `sha256_password` 时启用，应用通信仍建议使用 TLS。 |
| `migrate` | 否 | 启用迁移 API 和 `afastorm` CLI。 |
| `uuid` | 否 | 支持 `uuid::Uuid`。 |
| `chrono` | 否 | 支持文档列出的 chrono 日期和时间类型。 |
| `time` | 否 | 支持 `time` crate 的日期和时间类型。 |
| `rust_decimal` | 否 | 支持 `rust_decimal::Decimal`；PostgreSQL 使用 `NUMERIC`，MySQL 使用 `DECIMAL`；SQLx 的 SQLite 驱动不支持此类型。 |
| `bigdecimal` | 否 | 支持 `bigdecimal::BigDecimal`；PostgreSQL 使用 `NUMERIC`，MySQL 使用 `DECIMAL`；SQLx 的 SQLite 驱动不支持此类型。 |
| `ipnetwork` | 否 | 支持 `IpAddr` 和 `ipnetwork::IpNetwork`，同时启用 `postgres`。 |
| `ipnet` | 否 | 支持 `IpAddr` 和 `ipnet::IpNet`，同时启用 `postgres`。 |
| `mac_address` | 否 | 支持 `mac_address::MacAddress`，同时启用 `postgres`。 |
| `bit-vec` | 否 | 支持 `bit_vec::BitVec`，同时启用 `postgres`。 |

`serde_json::Value` 始终可用，不需要额外的 JSON feature。SQLite 将 JSON 存为文本，PostgreSQL
默认映射为 JSONB；MySQL 使用原生 `JSON`。MySQL 模型的 `String` 映射为 `VARCHAR(255)`，
因此可用于唯一约束和索引。具体行为见[SQLite 类型](./sqlite.md)、[PostgreSQL 类型](./postgres.md)和[MySQL 类型](./mysql.md)。

`ipnetwork`、`ipnet`、`mac_address` 和 `bit-vec` 会在编译时启用 PostgreSQL feature，因为 SQLx
提供的相关类型集成面向 PostgreSQL。开启这些 feature 后仍可连接 SQLite，其 SQLite 映射使用文本。

可选 feature 只启用 afastorm 明确支持的模型字段类型，并不意味着 derive 支持 SQLx 的所有类型。
详情见[模型](./models.md)。

## 示例

默认 SQLite 并启用迁移：

```toml
afastorm = { version = "0.0.3", features = ["migrate"] }
```

PostgreSQL、迁移、UUID 和 chrono：

```toml
afastorm = { version = "0.0.3", default-features = false, features = [
    "derive", "postgres", "migrate", "uuid", "chrono"
] }
```

MySQL、迁移：

```toml
afastorm = { version = "0.0.3", default-features = false, features = [
    "derive", "mysql", "migrate"
] }
```

在 PostgreSQL 中使用 Decimal 和 JSON：

```toml
afastorm = { version = "0.0.3", default-features = false, features = [
    "derive", "postgres", "rust_decimal"
] }
```

JSON 无需单独 feature；`rust_decimal` 用于启用可选 Decimal 模型字段类型。
