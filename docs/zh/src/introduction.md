# afastorm

`afastorm` 是基于 SQLx 的 Rust ORM，支持 SQLite、PostgreSQL 和 MySQL。它提供模型元数据、类型化
Repository、数据库迁移和事务操作。Repository 持有 ORM 连接上下文，因此每次操作不需要重复
传入连接池。

afastorm 与 AFaster 解耦，不包含 HTTP 管理端元数据或页面逻辑。框架集成可在 ORM registry
之外独立维护展示元数据。

## 特性

- 使用 Cargo feature 选择 SQLite、PostgreSQL、MySQL 和可选 SQLx 类型。
- 通过 `#[derive(Model)]` 生成模型元数据，并显式注册模型。
- 提供类型化 CRUD、条件查询和 JSON 路径查找。
- 支持软删除与乐观版本锁。
- 支持事务中的 Repository 操作。
- 提供迁移 API、迁移生成器和命令行工具。
- 通过 `Orm<DB>` 在编译期选择数据库后端；SQLite、PostgreSQL 和 MySQL 使用各自的 SQLx 原生驱动。

SQLite、PostgreSQL 和 MySQL 的类型映射并不完全相同，请分别查阅[SQLite 类型](./sqlite.md)、
[PostgreSQL 类型](./postgres.md)和[MySQL 类型](./mysql.md)。

最低支持 Rust 版本为 1.94，与 SQLx 0.9 的要求一致。
