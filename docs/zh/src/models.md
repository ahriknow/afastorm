# 模型

`#[derive(Model)]` 会为具名字段结构体生成表元数据、行解码、值转换和类型化字段代理。使用
Repository 前必须注册模型；注册本身不会创建或迁移数据库表。

每个字段代理都会生成关联常量，因此可直接使用 `User::id.asc()` 和 `User::id.desc()`。
旧的 `User::id()` 函数形式不会生成。

```rust,ignore
use afastorm::Model;

#[derive(Debug, Model)]
#[orm(table = "users")]
struct User {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(unique)]
    email: String,
    display_name: String,
    metadata: serde_json::Value,
    #[orm(soft_delete)]
    deleted_at: Option<String>,
    #[orm(version)]
    version: i64,
}
```

默认表名是结构体名称转为小写蛇形命名，不自动复数化，例如 `BlogPost` 对应 `blog_post`。
`#[orm(table = "...")]` 和 `#[orm(column = "...")]` 可分别覆盖表名和字段对应的列名。每个模型
最多声明一个主键、软删除字段和版本字段；`auto_increment` 必须与主键一起使用。

String 字段使用后端适当的映射。MySQL 默认使用 `VARCHAR(255)`；使用
`#[orm(length = 512)]` 可生成 `VARCHAR(512)`，使用 `#[orm(text)]` 可生成 `TEXT`。
这些属性要求字段是非空的 `String`，且不能同时使用。MySQL 不允许在 `TEXT` 上使用内联
`UNIQUE`约束；请改用长度受限的 `VARCHAR`、哈希列或前缀索引。

## 索引声明

字段上的 `#[orm(index)]` 创建单列普通索引；`#[orm(unique)]` 创建单列唯一约束/索引。
模型上的 `#[orm(index(field_a, field_b))]` 创建组合普通索引，字段名必须是结构体中的 Rust 字段名，
实际 SQL 使用映射后的数据库列名。需要组合唯一索引时，在同一模型属性的该索引后添加 `unique`：

```rust,ignore
#[derive(Debug, Model)]
#[orm(table = "uploaded_assets", index(user_id, file_md5), unique)]
struct UploadedAsset {
    user_id: String,
    file_md5: String,
}
```

索引名由 ORM 按 `idx_<表名>_<列名...>` 或 `uq_<表名>_<列名...>` 生成。模型级属性支持重复声明多个
索引；`unique` 修饰紧邻它前面的 `index(...)`。字段级 `index` 不接受参数；字段级 `index` 和 `unique`
不能同时使用。未知字段、被 `ignore` 的字段及重复列会在编译时报告错误。

在模型级 `#[orm(...)]` 属性中添加 `ignore_migration`，可使模型不参与 schema snapshot、
schema 语句生成和 `create_registered_tables`。该模型仍会注册，仍可使用 Repository。

对不属于数据库 schema 的 Rust 字段使用 `#[orm(ignore)]`：

```rust,ignore
#[derive(Debug, Model)]
struct User {
    id: i64,
    #[orm(ignore)]
    local_cache: LocalCache,
}
```

被忽略字段不会进入 schema 元数据、生成的 SQL 值、字段代理或数据库行解码。它必须实现
`Default`，以便 afastorm 从数据库行构造模型；该字段不能与其他 `#[orm(...)]` 字段属性组合。
如果模型还派生 SQLx `FromRow`，需为该字段添加 `#[sqlx(skip)]`。

## 生成式 `find_by` 方法

字段上的 `#[orm(find_by)]` 会生成单字段查找；模型上的 `find_by(...)` 会生成组合查找，多个值
使用 `AND` 组合：

```rust,ignore
#[derive(Debug, Model)]
#[orm(find_by(tenant_id, username))]
struct User {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(find_by)]
    email: String,
    tenant_id: i64,
    username: String,
}
```

上述声明会生成 `find_by_email` 和 `find_by_tenant_id_username`。模型级属性使用 Rust 字段名，
不是数据库列名；即使字段使用 `#[orm(column = "...")]` 重命名，查找属性仍写 Rust 字段名。
重复的方法名和未知字段会导致编译失败。可以重复声明多个模型级 `find_by(...)`。
字段级 `find_by` 不接受参数；模型级 `find_by(...)` 必须指定一个或多个有效字段名。无效声明会在
宏展开阶段报错。

方法由模型专属扩展 trait 提供，调用处需要导入该 trait：

```rust,ignore
use crate::models::{User, UserFindBy};

let user = orm.repo::<User>()?
    .find_by_tenant_id_username(7, "ada".to_owned())
    .await?;
```

返回类型为 `Result<Option<User>>`。方法只取一条匹配记录，不保证顺序，也不要求字段具有唯一约束。
对于 `Option<T>` 字段，参数类型是 `T`；要查询 SQL `NULL`，使用
`first_where(User::field.is_null())`。

## 生成式 JSON 查询

通过可重复的模型级 `find_json` 声明固定 JSON 路径及可用操作。字段级 `find_json` 不允许使用；
每条模型级声明都必须指定 JSON 路径和一个或多个操作：

```rust,ignore
#[derive(Debug, Model)]
#[orm(
    find_json(profile.settings.theme, eq, ne, string_match),
    find_json(profile.settings.age, numeric_compare),
    find_json(profile.settings, contains, has_key, has_any_keys, has_all_keys)
)]
struct User {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    profile: serde_json::Value,
}
```

路径第一段必须是 `serde_json::Value` 或 `Option<serde_json::Value>` 模型字段，之后的段落是
JSON 对象键，且必须为合法 Rust 标识符。方法名采用操作在前的形式，例如
`find_json_eq_profile_settings_theme`。未知字段、非 JSON 字段、无效路径和重复方法名会在
derive 阶段报错。宏检查的是 Rust 模型声明，不会在编译时读取外部数据库结构。

生成方法由 `UserFindJson` trait 提供。所有方法返回 `Result<Option<User>>`，查找第一条结果且
不保证顺序，并自动应用软删除过滤。

| 声明的操作 | 生成的方法 | 参数类型 | 含义 |
|---|---|---|---|
| `eq`、`ne` | `eq`、`ne` | `serde_json::Value` | JSON 值相等或不等；对象键顺序无关，数组顺序有关。 |
| `contains` | `contains` | `serde_json::Value` | 递归包含；对象键值子集和无序数组元素子集可匹配。 |
| `has_key` | `has_key` | `String` | 路径指向的对象包含指定键。 |
| `has_any_keys`、`has_all_keys` | 同名方法 | `Vec<String>` | 路径指向的对象包含任意或全部指定键。 |
| `numeric_compare` | `gt`、`gte`、`lt`、`lte` | `serde_json::Number` | 数值比较；缺失路径或非数字不匹配。 |
| `string_match` | `like`、`starts_with`、`ends_with`、`string_contains` | `String` | SQL 模式或字面字符串匹配。 |

相等和包含的值可用 `json!(...)` 构造，包括 JSON `null`。JSON `null` 与 SQL `NULL` 不同；
SQL 空值或不存在的路径不会匹配这些查找。`like` 中 `%`、`_` 是 SQL 通配符，其余字符串方法
按区分大小写的字面值匹配。SQLite 使用 JSON1；PostgreSQL 默认将 JSON 字段映射为 JSONB。
SQLite 和 PostgreSQL 支持这些 JSON 路径查询；MySQL 支持原生 JSON 存储，但暂不支持 `find_json`
查询。自定义 `Dialect` 若未实现 `render_json_lookup`，会明确返回不支持错误。

## 支持的模型字段类型

以下类型及其 `Option<T>` 形式可用于 derive：

- 始终可用：`bool`、`i16`、`i32`、`i64`、`f32`、`f64`、`String`、`Vec<u8>`、
  `serde_json::Value`。
- `uuid`：`uuid::Uuid`。
- `chrono`：`NaiveDate`、`NaiveTime`、`NaiveDateTime`、`DateTime<Utc>` 和
  `DateTime<FixedOffset>`。
- `time`：`Date`、`Time`、`PrimitiveDateTime` 和 `OffsetDateTime`。
- `rust_decimal`：PostgreSQL 和 MySQL 支持 `rust_decimal::Decimal`；`bigdecimal`：支持
  `bigdecimal::BigDecimal`。
- `ipnetwork`：`IpAddr`、`ipnetwork::IpNetwork`；`ipnet`：`IpAddr`、`ipnet::IpNet`。
- `mac_address`：`mac_address::MacAddress`；`bit-vec`：`bit_vec::BitVec`。

`sqlx::FromRow` 对模型不是必需的，afastorm 会自行解码派生模型；它也可用于 ORM
`query_as` 返回的自定义结果结构体。
SQLx 的 SQLite 驱动不支持 `rust_decimal` 和 `bigdecimal` 类型。

## 自定义类型

任意 newtype、具有不同 Rust 类型名的类型别名和自定义 SQLx 类型目前不能直接作为 derive 模型
字段。SQLx JSON wrapper 可通过 `#[orm(json)]` 声明字段类型；它必须为所选数据库实现 SQLx 的
`Type`、`Encode` 和 `Decode`，ORM 会将其映射为 SQLite `TEXT`、PostgreSQL `JSONB` 或 MySQL `JSON`。其他
自定义 newtype 和 SQLx 类型暂不支持。PostgreSQL 用户自定义 enum 和 composite 字段也不受支持。

自定义 SQL 可通过 `Orm::query_as` 或 `SelectBuilder` 执行。查询构造器支持内连接（`join`）、
左连接和右连接；用法见[Repository 与查询](./repositories.md)。连接标识符（如 `users.id`）会
校验，过滤值仍使用绑定参数。更复杂的连接条件或 SQL 功能可使用 `Orm::query_as`。非 JSON 的持久化
自定义字段可考虑在应用边界与 `String` 等内置类型相互转换，或手动实现 `Model`。

启用 `postgres` 后，模型可使用 `PgArray<T>` 和 `PgRange<T>`；支持元素、范围和限制见
[PostgreSQL 类型](./postgres.md)。它们不能用作 SQLite 模型字段。

## 软删除、自动时间戳和版本锁

`#[orm(soft_delete)]` 要求字段为 `Option<T>`。普通 Repository 读取和计数会过滤非空删除标记；
`delete` 设置标记，`restore` 清除标记，`force_delete` 执行物理删除。

软删除和自动时间戳支持 `bool`、`i32`、`i64`、`f32`、`f64`、`String`、
`serde_json::Value`、日期时间及 decimal 类型；不支持 `i16`、UUID、字节、网络、MAC、bit-vector、
数组和范围。数据库生成值的形式因后端和类型而异，选择字段类型前请查阅后端文档。

`#[orm(auto_create)]` 在插入时填充值；`#[orm(auto_update)]` 在插入和每次 Repository 更新时填值。
它们不能与主键、自增、软删除或版本属性组合。

`#[orm(version)]` 要求非空 `i32` 或 `i64`。插入时初始化为 `1`，成功的 Repository 更新、删除和
恢复都会递增版本。`save`/`update` 默认使用模型当前版本；过期写入返回乐观锁错误。

## 注册模型

```rust,ignore
use afastorm::{IndexDefinition, ModelRegistry};

let registry = ModelRegistry::new()
    .register::<User>()
    .register::<Post>();
let orm = orm.with_models(registry);
let users = orm.repo::<User>()?;
```

注册表为 Repository、schema 快照和集成层提供元数据。数据库表结构由迁移负责创建和演进。

## 注册索引

通过 `ModelRegistry::index` 注册索引：

```rust,ignore
let registry = ModelRegistry::new()
    .register::<User>()
    .index(
        IndexDefinition::new("idx_users_display_name", "users")
            .column("display_name"),
    );
let orm = orm.with_models(registry);
orm.create_registered_tables().await?;
```

索引定义会纳入 schema 快照和注册表建表操作。可多次调用 `.column(...)` 创建联合索引，并通过
`.unique()` 声明唯一索引。MySQL 不支持部分索引；`String` 字段映射为 `VARCHAR(255)`，
唯一字段和 String 索引列可直接建立索引，无需前缀长度。详见[MySQL 类型](./mysql.md)。
