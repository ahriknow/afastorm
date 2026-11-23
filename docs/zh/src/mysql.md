# MySQL 类型

启用 `mysql` feature 后可使用原生 SQLx MySQL 支持。`Orm::connect` 可接受
`mysql://user:password@127.0.0.1:3306/database` 形式的连接地址。

| Rust 字段类型 | MySQL 列 |
|---|---|
| `bool` | `TINYINT(1)` |
| `i16` | `SMALLINT` |
| `i32` | `INT` |
| `i64` / `Option<i64>` 主键 | `BIGINT` / `BIGINT AUTO_INCREMENT PRIMARY KEY` |
| `f32` | `FLOAT` |
| `f64` | `DOUBLE` |
| `String` | `VARCHAR(255)` |
| `#[orm(length = N)] String` | `VARCHAR(N)` |
| `#[orm(text)] String` | `TEXT` |
| `Vec<u8>` | `BLOB` |
| `serde_json::Value` | `JSON` |
| `Uuid` | 启用 `uuid` 后为 `BINARY(16)` |
| `chrono` / `time` 类型 | `DATE`、`TIME`、`DATETIME` 或 `TIMESTAMP` |
| `Decimal` / `BigDecimal` | `DECIMAL(65,30)` |

MySQL 不支持部分索引，为索引添加谓词会在生成 schema 时返回错误。`String` 字段映射为
`VARCHAR(255)`，因此标记 `#[orm(unique)]` 的字段以及注册索引中的 String 列无需前缀长度即可
建立索引。超过 255 个字符的文本可使用 `#[orm(length = N)]` 或 `#[orm(text)]`；
MySQL 不允许 `TEXT + UNIQUE`，这种场景应使用哈希列或前缀索引。

迁移 CLI 对 `migrate`、`status` 和 `rollback` 均支持 `mysql://` URL。集成测试应使用专用测试
数据库，并通过 `AFASTORM_MYSQL_TEST_DATABASE_URL` 提供连接地址。
