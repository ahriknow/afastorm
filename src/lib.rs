extern crate self as afastorm;

mod dialect;
mod error;
mod field;
#[cfg(feature = "migrate")]
pub mod migration;
mod model;
mod orm;
mod query;
mod registry;
mod sql_script;

pub use dialect::{Dialect, MysqlDialect, PostgresDialect, SqliteDialect};
pub use error::{Error, Result};
pub use field::{
    BindValue, Condition, Field, JsonOperator, ModelField, Operator, OrderBy, SortDirection,
};
pub use model::{
    FieldDefault, FieldInfo, FieldType, IndexColumn, IndexDefinition, IndexPredicate, Model,
    ModelIndexInfo, ModelInfo, ModelMetadata, SchemaField, SchemaIndex, SchemaModel,
    SchemaSnapshot,
};
pub use orm::{
    AppliedMigration, Migration, Orm, OrmTransaction, Repository, SqlQuery, TransactionQuery,
    TransactionRepository,
};
pub use query::{
    DeleteBuilder, InsertBuilder, QueryResult, SelectBuilder, Statement, UpdateBuilder,
};
pub use registry::{ModelRegistry, RegisteredModel};
pub use sqlx::{self, Database, FromRow, Row};

#[cfg(feature = "postgres")]
pub type PgArray<T> = Vec<T>;
#[cfg(feature = "postgres")]
pub type PgRange<T> = sqlx::postgres::types::PgRange<T>;

pub trait OrmDatabase: Database + Send + Sync + 'static {
    type SqlxArguments: sqlx::Arguments<Database = Self> + sqlx::IntoArguments<Self>;
    type Dialect: Dialect + Default + Clone;

    fn dialect() -> Self::Dialect;

    fn json_parameter(value: serde_json::Value) -> BindValue<Self>
    where
        Self: Sized;

    fn string_parameter(value: String) -> BindValue<Self>
    where
        Self: Sized;

    fn i64_parameter(value: i64) -> BindValue<Self>
    where
        Self: Sized;

    fn bool_parameter(value: bool) -> BindValue<Self>
    where
        Self: Sized;

    fn rows_affected(result: &Self::QueryResult) -> u64;

    fn last_insert_id(result: &Self::QueryResult) -> Option<i64>;

    fn decode_string(row: &Self::Row, index: usize) -> sqlx::Result<String>;

    fn decode_i64(row: &Self::Row, index: usize) -> sqlx::Result<i64>;

    fn decode<T>(row: &Self::Row, index: usize) -> sqlx::Result<T>
    where
        Self: Sized,
        for<'r> T: sqlx::Decode<'r, Self> + sqlx::Type<Self>;

    fn decode_named<T>(row: &Self::Row, name: &str) -> sqlx::Result<T>
    where
        Self: Sized,
        for<'r> T: sqlx::Decode<'r, Self> + sqlx::Type<Self>;
}

#[cfg(feature = "postgres")]
impl OrmDatabase for sqlx::Postgres {
    type SqlxArguments = sqlx::postgres::PgArguments;
    type Dialect = PostgresDialect;

    fn dialect() -> Self::Dialect {
        PostgresDialect
    }

    fn json_parameter(value: serde_json::Value) -> BindValue<Self> {
        BindValue::new(sqlx::types::Json(value))
    }

    fn string_parameter(value: String) -> BindValue<Self> {
        BindValue::new(value)
    }

    fn i64_parameter(value: i64) -> BindValue<Self> {
        BindValue::new(value)
    }

    fn bool_parameter(value: bool) -> BindValue<Self> {
        BindValue::new(value)
    }

    fn rows_affected(result: &Self::QueryResult) -> u64 {
        result.rows_affected()
    }

    fn last_insert_id(_: &Self::QueryResult) -> Option<i64> {
        None
    }

    fn decode_string(row: &Self::Row, index: usize) -> sqlx::Result<String> {
        sqlx::Row::try_get(row, index)
    }

    fn decode_i64(row: &Self::Row, index: usize) -> sqlx::Result<i64> {
        sqlx::Row::try_get(row, index)
    }

    fn decode<T>(row: &Self::Row, index: usize) -> sqlx::Result<T>
    where
        for<'r> T: sqlx::Decode<'r, Self> + sqlx::Type<Self>,
    {
        sqlx::Row::try_get(row, index)
    }

    fn decode_named<T>(row: &Self::Row, name: &str) -> sqlx::Result<T>
    where
        for<'r> T: sqlx::Decode<'r, Self> + sqlx::Type<Self>,
    {
        sqlx::Row::try_get(row, name)
    }
}

#[cfg(feature = "sqlite")]
impl OrmDatabase for sqlx::Sqlite {
    type SqlxArguments = sqlx::sqlite::SqliteArguments;
    type Dialect = SqliteDialect;

    fn dialect() -> Self::Dialect {
        SqliteDialect
    }

    fn json_parameter(value: serde_json::Value) -> BindValue<Self> {
        BindValue::new(value.to_string())
    }

    fn string_parameter(value: String) -> BindValue<Self> {
        BindValue::new(value)
    }

    fn i64_parameter(value: i64) -> BindValue<Self> {
        BindValue::new(value)
    }

    fn bool_parameter(value: bool) -> BindValue<Self> {
        BindValue::new(value)
    }

    fn rows_affected(result: &Self::QueryResult) -> u64 {
        result.rows_affected()
    }
    fn last_insert_id(result: &Self::QueryResult) -> Option<i64> {
        let id = result.last_insert_rowid();
        (id != 0).then_some(id)
    }

    fn decode_string(row: &Self::Row, index: usize) -> sqlx::Result<String> {
        sqlx::Row::try_get(row, index)
    }

    fn decode_i64(row: &Self::Row, index: usize) -> sqlx::Result<i64> {
        sqlx::Row::try_get(row, index)
    }

    fn decode<T>(row: &Self::Row, index: usize) -> sqlx::Result<T>
    where
        for<'r> T: sqlx::Decode<'r, Self> + sqlx::Type<Self>,
    {
        sqlx::Row::try_get(row, index)
    }

    fn decode_named<T>(row: &Self::Row, name: &str) -> sqlx::Result<T>
    where
        for<'r> T: sqlx::Decode<'r, Self> + sqlx::Type<Self>,
    {
        sqlx::Row::try_get(row, name)
    }
}

#[cfg(feature = "mysql")]
impl OrmDatabase for sqlx::MySql {
    type SqlxArguments = sqlx::mysql::MySqlArguments;
    type Dialect = MysqlDialect;

    fn dialect() -> Self::Dialect {
        MysqlDialect
    }

    fn json_parameter(value: serde_json::Value) -> BindValue<Self> {
        BindValue::new(sqlx::types::Json(value))
    }

    fn string_parameter(value: String) -> BindValue<Self> {
        BindValue::new(value)
    }

    fn i64_parameter(value: i64) -> BindValue<Self> {
        BindValue::new(value)
    }

    fn bool_parameter(value: bool) -> BindValue<Self> {
        BindValue::new(value)
    }

    fn rows_affected(result: &Self::QueryResult) -> u64 {
        result.rows_affected()
    }
    fn last_insert_id(result: &Self::QueryResult) -> Option<i64> {
        let id = result.last_insert_id();
        (id != 0).then_some(id as i64)
    }

    fn decode_string(row: &Self::Row, index: usize) -> sqlx::Result<String> {
        sqlx::Row::try_get(row, index)
    }

    fn decode_i64(row: &Self::Row, index: usize) -> sqlx::Result<i64> {
        sqlx::Row::try_get(row, index)
    }

    fn decode<T>(row: &Self::Row, index: usize) -> sqlx::Result<T>
    where
        for<'r> T: sqlx::Decode<'r, Self> + sqlx::Type<Self>,
    {
        sqlx::Row::try_get(row, index)
    }

    fn decode_named<T>(row: &Self::Row, name: &str) -> sqlx::Result<T>
    where
        for<'r> T: sqlx::Decode<'r, Self> + sqlx::Type<Self>,
    {
        sqlx::Row::try_get(row, name)
    }
}

#[cfg(feature = "postgres")]
pub type DefaultDatabase = sqlx::Postgres;
#[cfg(all(feature = "mysql", not(feature = "postgres"), not(feature = "sqlite")))]
pub type DefaultDatabase = sqlx::MySql;
#[cfg(all(feature = "sqlite", not(feature = "postgres"), not(feature = "mysql")))]
pub type DefaultDatabase = sqlx::Sqlite;
#[cfg(feature = "derive")]
pub use afastorm_derive::Model;
