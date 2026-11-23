# MySQL Types

Enable the `mysql` feature for native SQLx MySQL support. `Orm::connect` accepts MySQL URLs such
as `mysql://user:password@127.0.0.1:3306/database`.

| Rust field type | MySQL column |
|---|---|
| `bool` | `TINYINT(1)` |
| `i16` | `SMALLINT` |
| `i32` | `INT` |
| `i64` / `Option<i64>` primary key | `BIGINT` / `BIGINT AUTO_INCREMENT PRIMARY KEY` |
| `f32` | `FLOAT` |
| `f64` | `DOUBLE` |
| `String` | `VARCHAR(255)` |
| `#[orm(length = N)] String` | `VARCHAR(N)` |
| `#[orm(text)] String` | `TEXT` |
| `Vec<u8>` | `BLOB` |
| `serde_json::Value` | `JSON` |
| `Uuid` | `BINARY(16)` with the `uuid` feature |
| `chrono` / `time` types | `DATE`, `TIME`, `DATETIME`, or `TIMESTAMP` |
| `Decimal` / `BigDecimal` | `DECIMAL(65,30)` |

MySQL has no partial index support. Declaring an index predicate produces a schema-generation
error. `String` fields map to `VARCHAR(255)`, so fields marked `#[orm(unique)]` and String columns
used by registered indexes are indexable without MySQL prefix lengths. Values longer than 255
characters can use `#[orm(length = N)]` or `#[orm(text)]`. MySQL rejects `TEXT + UNIQUE`;
use a hash or a prefix index for that case.

The migration CLI accepts `mysql://` URLs for `migrate`, `status`, and `rollback`. Use a dedicated
test database and set `AFASTORM_MYSQL_TEST_DATABASE_URL` for integration tests.
