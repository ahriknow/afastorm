extern crate self as afastorm;

mod config;
mod dialect;
mod error;
mod field;
#[cfg(feature = "migrate")]
pub mod migration;
mod model;
mod orm;
#[cfg(feature = "postgres")]
mod postgres_types;
mod query;
mod registry;

pub use config::OrmDriver;
pub use dialect::{Dialect, PostgresDialect, SqliteDialect};
pub use error::{Error, Result};
pub use field::{
    Condition, Field, IntoValue, JsonOperator, ModelField, Operator, OrderBy, SortDirection, Value,
};
pub use model::{FieldInfo, FieldType, Model, ModelInfo, SchemaField, SchemaModel, SchemaSnapshot};
pub use orm::{
    AppliedMigration, Migration, Orm, OrmDecode, OrmFromRow, OrmRow, OrmTransaction, Repository,
    SqlQuery, TransactionRepository,
};
#[cfg(feature = "postgres")]
pub use postgres_types::{PgArray, PgArrayElement, PgRange, PgRangeElement};
pub use query::{QueryResult, SelectBuilder, Statement};
pub use registry::{ModelRegistry, RegisteredModel};
pub use sqlx::Row;
pub use sqlx::{FromRow, any::AnyRow};

#[cfg(feature = "derive")]
pub use afastorm_derive::Model;

pub fn decode_bool(row: &AnyRow, column: &str) -> Result<bool> {
    use sqlx::{ValueRef, any::AnyTypeInfoKind};

    match row.try_get_raw(column)?.type_info().kind() {
        AnyTypeInfoKind::Bool => Ok(row.try_get(column)?),
        kind if kind.is_integer() => Ok(row.try_get::<i64, _>(column)? != 0),
        kind => Err(Error::Query(format!(
            "cannot decode boolean column `{column}` from {kind:?}"
        ))),
    }
}

pub fn decode_optional_bool(row: &AnyRow, column: &str) -> Result<Option<bool>> {
    use sqlx::ValueRef;

    if row.try_get_raw(column)?.is_null() {
        Ok(None)
    } else {
        decode_bool(row, column).map(Some)
    }
}

pub fn decode_json(row: &AnyRow, column: &str) -> Result<serde_json::Value> {
    let json: String = row.try_get(column)?;
    serde_json::from_str(&json)
        .map_err(|error| Error::Query(format!("invalid JSON in column `{column}`: {error}")))
}

pub fn decode_optional_json(row: &AnyRow, column: &str) -> Result<Option<serde_json::Value>> {
    use sqlx::ValueRef;

    if row.try_get_raw(column)?.is_null() {
        Ok(None)
    } else {
        decode_json(row, column).map(Some)
    }
}
