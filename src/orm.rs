use std::{marker::PhantomData, ops::AsyncFnOnce, sync::Arc};

#[cfg(feature = "postgres")]
use sqlx::postgres::{PgArguments, PgPoolOptions, Postgres};
#[cfg(feature = "sqlite")]
use sqlx::sqlite::{Sqlite, SqliteArguments, SqlitePoolOptions};
use sqlx::{
    Any, Arguments, AssertSqlSafe, FromRow, Pool, Row, Transaction, ValueRef,
    any::{AnyArguments, AnyConnectOptions, AnyPoolOptions, install_default_drivers},
};

use crate::{
    Dialect, Error, Model, ModelRegistry, OrmDriver, QueryResult, Result, SchemaField, SchemaModel,
    SchemaSnapshot, Statement, Value,
    query::{
        build_column_definition, build_create_table, delete_statement, insert_statement,
        update_statement,
    },
};

#[cfg(feature = "postgres")]
use crate::PostgresDialect;
#[cfg(feature = "sqlite")]
use crate::SqliteDialect;

#[derive(Clone)]
struct OrmInner {
    pool: DriverPool,
    dialect: Arc<dyn Dialect>,
    driver: OrmDriver,
    registry: ModelRegistry,
    admin_token: Option<String>,
    admin_url: Option<String>,
}

#[derive(Clone)]
enum DriverPool {
    #[cfg(feature = "sqlite")]
    Sqlite(Pool<Sqlite>),
    #[cfg(feature = "postgres")]
    Postgres(Pool<Postgres>),
    Custom(Pool<Any>),
}

pub enum OrmRow {
    #[cfg(feature = "sqlite")]
    Sqlite(sqlx::sqlite::SqliteRow),
    #[cfg(feature = "postgres")]
    Postgres(sqlx::postgres::PgRow),
    Custom(sqlx::any::AnyRow),
}

pub trait OrmFromRow: Send + Unpin + Sized {
    #[cfg(feature = "sqlite")]
    fn from_sqlite_row(row: &sqlx::sqlite::SqliteRow) -> std::result::Result<Self, sqlx::Error>;

    #[cfg(feature = "postgres")]
    fn from_postgres_row(row: &sqlx::postgres::PgRow) -> std::result::Result<Self, sqlx::Error>;

    fn from_custom_row(row: &sqlx::any::AnyRow) -> std::result::Result<Self, sqlx::Error>;
}

#[cfg(all(feature = "sqlite", feature = "postgres"))]
impl<T> OrmFromRow for T
where
    T: Send
        + Unpin
        + for<'row> FromRow<'row, sqlx::sqlite::SqliteRow>
        + for<'row> FromRow<'row, sqlx::postgres::PgRow>
        + for<'row> FromRow<'row, sqlx::any::AnyRow>,
{
    fn from_sqlite_row(row: &sqlx::sqlite::SqliteRow) -> std::result::Result<Self, sqlx::Error> {
        T::from_row(row)
    }

    fn from_postgres_row(row: &sqlx::postgres::PgRow) -> std::result::Result<Self, sqlx::Error> {
        T::from_row(row)
    }

    fn from_custom_row(row: &sqlx::any::AnyRow) -> std::result::Result<Self, sqlx::Error> {
        T::from_row(row)
    }
}

#[cfg(all(feature = "sqlite", not(feature = "postgres")))]
impl<T> OrmFromRow for T
where
    T: Send
        + Unpin
        + for<'row> FromRow<'row, sqlx::sqlite::SqliteRow>
        + for<'row> FromRow<'row, sqlx::any::AnyRow>,
{
    fn from_sqlite_row(row: &sqlx::sqlite::SqliteRow) -> std::result::Result<Self, sqlx::Error> {
        T::from_row(row)
    }

    fn from_custom_row(row: &sqlx::any::AnyRow) -> std::result::Result<Self, sqlx::Error> {
        T::from_row(row)
    }
}

#[cfg(all(feature = "postgres", not(feature = "sqlite")))]
impl<T> OrmFromRow for T
where
    T: Send
        + Unpin
        + for<'row> FromRow<'row, sqlx::postgres::PgRow>
        + for<'row> FromRow<'row, sqlx::any::AnyRow>,
{
    fn from_postgres_row(row: &sqlx::postgres::PgRow) -> std::result::Result<Self, sqlx::Error> {
        T::from_row(row)
    }

    fn from_custom_row(row: &sqlx::any::AnyRow) -> std::result::Result<Self, sqlx::Error> {
        T::from_row(row)
    }
}

#[cfg(not(any(feature = "sqlite", feature = "postgres")))]
impl<T> OrmFromRow for T
where
    T: Send + Unpin + for<'row> FromRow<'row, sqlx::any::AnyRow>,
{
    fn from_custom_row(row: &sqlx::any::AnyRow) -> std::result::Result<Self, sqlx::Error> {
        T::from_row(row)
    }
}

impl OrmRow {
    pub fn decode<T: OrmFromRow>(&self) -> Result<T> {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(row) => T::from_sqlite_row(row).map_err(Error::from),
            #[cfg(feature = "postgres")]
            Self::Postgres(row) => T::from_postgres_row(row).map_err(Error::from),
            Self::Custom(row) => T::from_custom_row(row).map_err(Error::from),
        }
    }

    fn is_null(&self, column: &str) -> Result<bool> {
        match self {
            #[cfg(feature = "sqlite")]
            Self::Sqlite(row) => Ok(row.try_get_raw(column)?.is_null()),
            #[cfg(feature = "postgres")]
            Self::Postgres(row) => Ok(row.try_get_raw(column)?.is_null()),
            Self::Custom(row) => Ok(row.try_get_raw(column)?.is_null()),
        }
    }
}

pub trait OrmDecode: Sized {
    fn decode(row: &OrmRow, column: &str) -> Result<Self>;
}

impl<T: OrmDecode> OrmDecode for Option<T> {
    fn decode(row: &OrmRow, column: &str) -> Result<Self> {
        if row.is_null(column)? {
            Ok(None)
        } else {
            T::decode(row, column).map(Some)
        }
    }
}

macro_rules! impl_orm_decode_shared {
    ($($type:ty),+ $(,)?) => {
        $(
            impl OrmDecode for $type {
                fn decode(row: &OrmRow, column: &str) -> Result<Self> {
                    match row {
                        #[cfg(feature = "sqlite")]
                        OrmRow::Sqlite(row) => Ok(row.try_get(column)?),
                        #[cfg(feature = "postgres")]
                        OrmRow::Postgres(row) => Ok(row.try_get(column)?),
                        OrmRow::Custom(row) => Ok(row.try_get(column)?),
                    }
                }
            }
        )+
    };
}

#[cfg(any(
    feature = "uuid",
    feature = "chrono",
    feature = "time",
    feature = "rust_decimal",
    feature = "bigdecimal",
    feature = "ipnetwork",
    feature = "ipnet",
    feature = "mac_address",
    feature = "bit-vec"
))]
macro_rules! impl_orm_decode_native {
    ($type:ty) => {
        impl OrmDecode for $type {
            fn decode(row: &OrmRow, column: &str) -> Result<Self> {
                match row {
                    #[cfg(feature = "sqlite")]
                    OrmRow::Sqlite(row) => Ok(row.try_get(column)?),
                    #[cfg(feature = "postgres")]
                    OrmRow::Postgres(row) => Ok(row.try_get(column)?),
                    OrmRow::Custom(_) => Err(Error::UnsupportedFieldType(stringify!($type))),
                }
            }
        }
    };
}

#[cfg(any(
    feature = "rust_decimal",
    feature = "bigdecimal",
    feature = "ipnetwork",
    feature = "ipnet",
    feature = "mac_address"
))]
macro_rules! impl_orm_decode_postgres_only {
    ($type:ty) => {
        impl OrmDecode for $type {
            fn decode(row: &OrmRow, column: &str) -> Result<Self> {
                match row {
                    #[cfg(feature = "sqlite")]
                    OrmRow::Sqlite(row) => {
                        let value: String = row.try_get(column)?;
                        value.parse().map_err(|error| {
                            Error::Query(format!("could not decode {column}: {error}"))
                        })
                    }
                    #[cfg(feature = "postgres")]
                    OrmRow::Postgres(row) => Ok(row.try_get(column)?),
                    OrmRow::Custom(row) => {
                        let value: String = row.try_get(column)?;
                        value.parse().map_err(|error| {
                            Error::Query(format!("could not decode {column}: {error}"))
                        })
                    }
                }
            }
        }
    };
}

impl_orm_decode_shared!(bool, i16, i32, i64, f32, f64, String, Vec<u8>);

impl OrmDecode for serde_json::Value {
    fn decode(row: &OrmRow, column: &str) -> Result<Self> {
        match row {
            #[cfg(feature = "sqlite")]
            OrmRow::Sqlite(row) => {
                let value: String = row.try_get(column)?;
                serde_json::from_str(&value)
                    .map_err(|error| Error::Query(format!("invalid JSON column: {error}")))
            }
            #[cfg(feature = "postgres")]
            OrmRow::Postgres(row) => {
                use sqlx::TypeInfo;

                if row
                    .try_get_raw(column)?
                    .type_info()
                    .name()
                    .eq_ignore_ascii_case("TEXT")
                {
                    let value: String = row.try_get(column)?;
                    serde_json::from_str(&value)
                        .map_err(|error| Error::Query(format!("invalid JSON column: {error}")))
                } else {
                    let value: sqlx::types::Json<Self> = row.try_get(column)?;
                    Ok(value.0)
                }
            }
            OrmRow::Custom(row) => {
                let value: String = row.try_get(column)?;
                serde_json::from_str(&value)
                    .map_err(|error| Error::Query(format!("invalid JSON column: {error}")))
            }
        }
    }
}

#[cfg(feature = "uuid")]
impl_orm_decode_native!(uuid::Uuid);
#[cfg(feature = "chrono")]
impl_orm_decode_native!(chrono::NaiveDate);
#[cfg(feature = "chrono")]
impl_orm_decode_native!(chrono::NaiveTime);
#[cfg(feature = "chrono")]
impl_orm_decode_native!(chrono::NaiveDateTime);
#[cfg(feature = "chrono")]
impl_orm_decode_native!(chrono::DateTime<chrono::Utc>);
#[cfg(feature = "chrono")]
impl_orm_decode_native!(chrono::DateTime<chrono::FixedOffset>);
#[cfg(feature = "time")]
impl_orm_decode_native!(time::Date);
#[cfg(feature = "time")]
impl_orm_decode_native!(time::Time);
#[cfg(feature = "time")]
impl_orm_decode_native!(time::PrimitiveDateTime);
#[cfg(feature = "time")]
impl_orm_decode_native!(time::OffsetDateTime);
#[cfg(feature = "rust_decimal")]
impl_orm_decode_postgres_only!(rust_decimal::Decimal);
#[cfg(feature = "bigdecimal")]
impl_orm_decode_postgres_only!(bigdecimal::BigDecimal);
#[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
impl_orm_decode_postgres_only!(std::net::IpAddr);
#[cfg(feature = "ipnetwork")]
impl_orm_decode_postgres_only!(ipnetwork::IpNetwork);
#[cfg(feature = "ipnet")]
impl_orm_decode_postgres_only!(ipnet::IpNet);
#[cfg(feature = "mac_address")]
impl_orm_decode_postgres_only!(mac_address::MacAddress);
#[cfg(feature = "bit-vec")]
impl OrmDecode for bit_vec::BitVec {
    fn decode(row: &OrmRow, column: &str) -> Result<Self> {
        match row {
            #[cfg(feature = "sqlite")]
            OrmRow::Sqlite(row) => {
                let value: String = row.try_get(column)?;
                parse_bit_vec(&value)
            }
            #[cfg(feature = "postgres")]
            OrmRow::Postgres(row) => Ok(row.try_get(column)?),
            OrmRow::Custom(row) => {
                let value: String = row.try_get(column)?;
                parse_bit_vec(&value)
            }
        }
    }
}

#[cfg(feature = "bit-vec")]
fn parse_bit_vec(value: &str) -> Result<bit_vec::BitVec> {
    let bits = value
        .chars()
        .map(|bit| match bit {
            '0' => Ok(false),
            '1' => Ok(true),
            _ => Err(Error::Query(format!("invalid bit vector: {value}"))),
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(bit_vec::BitVec::from_fn(bits.len(), |index| bits[index]))
}

#[derive(Clone)]
pub struct Orm {
    inner: Arc<OrmInner>,
}

impl Orm {
    pub async fn connect(database_url: impl AsRef<str>) -> Result<Self> {
        install_default_drivers();
        let url = database_url.as_ref();
        let driver = if url.starts_with("sqlite:") {
            OrmDriver::Sqlite
        } else if url.starts_with("postgres://") || url.starts_with("postgresql://") {
            OrmDriver::Postgres
        } else {
            return Err(Error::Config(
                "database URL must start with `sqlite:`, `postgres://`, or `postgresql://`"
                    .to_owned(),
            ));
        };
        let (pool, dialect): (DriverPool, Arc<dyn Dialect>) = match driver {
            OrmDriver::Sqlite => {
                #[cfg(feature = "sqlite")]
                {
                    let is_memory = url.contains(":memory:") || url.contains("mode=memory");
                    let pool = SqlitePoolOptions::new()
                        .max_connections(if is_memory { 1 } else { 5 })
                        .connect(url)
                        .await
                        .map_err(|source| Error::Connect {
                            driver: "SQLite".to_owned(),
                            source,
                        })?;
                    (DriverPool::Sqlite(pool), Arc::new(SqliteDialect))
                }
                #[cfg(not(feature = "sqlite"))]
                {
                    return Err(Error::Config(
                        "SQLite support is disabled; enable the `sqlite` feature".to_owned(),
                    ));
                }
            }
            OrmDriver::Postgres => {
                #[cfg(feature = "postgres")]
                {
                    let pool = PgPoolOptions::new()
                        .max_connections(10)
                        .connect(url)
                        .await
                        .map_err(|source| Error::Connect {
                            driver: "PostgreSQL".to_owned(),
                            source,
                        })?;
                    (DriverPool::Postgres(pool), Arc::new(PostgresDialect))
                }
                #[cfg(not(feature = "postgres"))]
                {
                    return Err(Error::Config(
                        "PostgreSQL support is disabled; enable the `postgres` feature".to_owned(),
                    ));
                }
            }
            OrmDriver::Custom => unreachable!("custom driver URLs are not inferred"),
        };
        Ok(Self {
            inner: Arc::new(OrmInner {
                pool,
                dialect,
                driver,
                registry: ModelRegistry::new(),
                admin_token: None,
                admin_url: None,
            }),
        })
    }

    pub async fn connect_with_dialect(
        url: &str,
        dialect: impl Dialect,
        max_connections: u32,
    ) -> Result<Self> {
        if max_connections == 0 {
            return Err(Error::Config(
                "custom driver max_connections must be greater than zero".to_owned(),
            ));
        }
        install_default_drivers();
        let options: AnyConnectOptions = url
            .parse()
            .map_err(|error| Error::Config(format!("invalid database URL: {error}")))?;
        let pool = AnyPoolOptions::new()
            .max_connections(max_connections)
            .connect_with(options)
            .await
            .map_err(|source| Error::Connect {
                driver: "custom SQLx Any driver".to_owned(),
                source,
            })?;
        Ok(Self {
            inner: Arc::new(OrmInner {
                pool: DriverPool::Custom(pool),
                dialect: Arc::new(dialect),
                driver: OrmDriver::Custom,
                registry: ModelRegistry::new(),
                admin_token: None,
                admin_url: None,
            }),
        })
    }

    pub fn driver(&self) -> OrmDriver {
        self.inner.driver
    }

    pub fn dialect(&self) -> &dyn Dialect {
        self.inner.dialect.as_ref()
    }

    pub fn with_models(mut self, registry: ModelRegistry) -> Self {
        Arc::make_mut(&mut self.inner).registry = registry;
        self
    }

    pub fn with_admin_token(mut self, token: impl Into<String>) -> Self {
        Arc::make_mut(&mut self.inner).admin_token = Some(token.into());
        self
    }

    pub fn with_admin_url(mut self, url: impl Into<String>) -> Self {
        Arc::make_mut(&mut self.inner).admin_url = Some(url.into());
        self
    }

    pub fn registry(&self) -> &ModelRegistry {
        &self.inner.registry
    }

    pub fn admin_token(&self) -> Option<&str> {
        self.inner.admin_token.as_deref()
    }

    pub fn admin_url(&self) -> Option<&str> {
        self.inner.admin_url.as_deref()
    }

    pub fn model_metadata(&self) -> Vec<&'static crate::ModelInfo> {
        self.inner
            .registry
            .models()
            .iter()
            .map(|model| model.info)
            .collect()
    }

    pub fn schema_statements(&self) -> Result<Vec<Statement>> {
        self.inner
            .registry
            .models()
            .iter()
            .map(|model| build_create_table(self.dialect(), model.info))
            .collect()
    }

    pub fn schema_snapshot(&self) -> Result<SchemaSnapshot> {
        let models = self
            .inner
            .registry
            .models()
            .iter()
            .map(|registered| {
                let info = registered.info;
                let create_sql = build_create_table(self.dialect(), info)?.sql;
                let fields = info
                    .fields
                    .iter()
                    .map(|field| {
                        Ok(SchemaField {
                            column_name: field.column_name.to_owned(),
                            definition: build_column_definition(self.dialect(), field)?,
                            nullable: field.nullable,
                            unique: field.unique,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok(SchemaModel {
                    table_name: info.table_name.to_owned(),
                    create_sql,
                    fields,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(SchemaSnapshot {
            format_version: 1,
            driver: self.inner.dialect.name().to_owned(),
            models,
        })
    }

    pub fn write_schema_snapshot(&self, path: impl AsRef<std::path::Path>) -> Result<()> {
        let snapshot = self.schema_snapshot()?;
        let json = serde_json::to_vec_pretty(&snapshot).map_err(|error| {
            Error::Query(format!("could not serialize schema snapshot: {error}"))
        })?;
        std::fs::write(path, json)?;
        Ok(())
    }

    pub async fn create_registered_tables(&self) -> Result<()> {
        for statement in self.schema_statements()? {
            self.execute(&statement).await?;
        }
        Ok(())
    }

    pub fn repo<M: Model>(&self) -> Result<Repository<M>> {
        self.inner.registry.require::<M>()?;
        Ok(Repository {
            orm: self.clone(),
            _model: PhantomData,
        })
    }

    pub async fn begin(&self) -> Result<OrmTransaction> {
        let transaction = match &self.inner.pool {
            #[cfg(feature = "sqlite")]
            DriverPool::Sqlite(pool) => TransactionKind::Sqlite(pool.begin().await?),
            #[cfg(feature = "postgres")]
            DriverPool::Postgres(pool) => TransactionKind::Postgres(pool.begin().await?),
            DriverPool::Custom(pool) => TransactionKind::Custom(pool.begin().await?),
        };
        Ok(OrmTransaction {
            transaction: Some(transaction),
            dialect: self.inner.dialect.clone(),
            registry: self.inner.registry.clone(),
        })
    }

    pub async fn transaction<F, T>(&self, callback: F) -> Result<T>
    where
        F: for<'a> AsyncFnOnce(&'a mut OrmTransaction) -> Result<T>,
    {
        let mut transaction = self.begin().await?;
        match callback(&mut transaction).await {
            Ok(value) => {
                transaction.commit().await?;
                Ok(value)
            }
            Err(error) => match transaction.rollback().await {
                Ok(()) => Err(error),
                Err(rollback_error) => Err(Error::Query(format!(
                    "transaction callback failed: {error}; rollback failed: {rollback_error}"
                ))),
            },
        }
    }

    pub async fn execute(&self, statement: &Statement) -> Result<QueryResult> {
        let sql = AssertSqlSafe(statement.sql.as_str());
        match &self.inner.pool {
            #[cfg(feature = "sqlite")]
            DriverPool::Sqlite(pool) => {
                let result =
                    sqlx::query_with::<Sqlite, _>(sql, build_sqlite_arguments(&statement.binds)?)
                        .execute(pool)
                        .await?;
                Ok(QueryResult {
                    rows_affected: result.rows_affected(),
                    last_insert_id: Some(result.last_insert_rowid()),
                })
            }
            #[cfg(feature = "postgres")]
            DriverPool::Postgres(pool) => {
                let result = sqlx::query_with::<Postgres, _>(
                    sql,
                    build_postgres_arguments(&statement.binds)?,
                )
                .execute(pool)
                .await?;
                Ok(QueryResult {
                    rows_affected: result.rows_affected(),
                    last_insert_id: None,
                })
            }
            DriverPool::Custom(pool) => {
                let result = sqlx::query_with::<Any, _>(sql, build_arguments(&statement.binds)?)
                    .execute(pool)
                    .await?;
                Ok(QueryResult {
                    rows_affected: result.rows_affected(),
                    last_insert_id: result.last_insert_id(),
                })
            }
        }
    }

    pub async fn fetch_all<T>(&self, statement: &Statement) -> Result<Vec<T>>
    where
        T: OrmFromRow,
    {
        self.fetch_rows(statement)
            .await?
            .iter()
            .map(OrmRow::decode)
            .collect()
    }

    pub async fn fetch_rows(&self, statement: &Statement) -> Result<Vec<OrmRow>> {
        let sql = AssertSqlSafe(statement.sql.as_str());
        match &self.inner.pool {
            #[cfg(feature = "sqlite")]
            DriverPool::Sqlite(pool) => Ok(sqlx::query_with::<Sqlite, _>(
                sql,
                build_sqlite_arguments(&statement.binds)?,
            )
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(OrmRow::Sqlite)
            .collect()),
            #[cfg(feature = "postgres")]
            DriverPool::Postgres(pool) => Ok(sqlx::query_with::<Postgres, _>(
                sql,
                build_postgres_arguments(&statement.binds)?,
            )
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(OrmRow::Postgres)
            .collect()),
            DriverPool::Custom(pool) => Ok(sqlx::query_with::<Any, _>(
                sql,
                build_arguments(&statement.binds)?,
            )
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(OrmRow::Custom)
            .collect()),
        }
    }

    pub async fn fetch_optional<T>(&self, statement: &Statement) -> Result<Option<T>>
    where
        T: OrmFromRow,
    {
        let sql = AssertSqlSafe(statement.sql.as_str());
        let row = match &self.inner.pool {
            #[cfg(feature = "sqlite")]
            DriverPool::Sqlite(pool) => {
                sqlx::query_with::<Sqlite, _>(sql, build_sqlite_arguments(&statement.binds)?)
                    .fetch_optional(pool)
                    .await?
                    .map(OrmRow::Sqlite)
            }
            #[cfg(feature = "postgres")]
            DriverPool::Postgres(pool) => {
                sqlx::query_with::<Postgres, _>(sql, build_postgres_arguments(&statement.binds)?)
                    .fetch_optional(pool)
                    .await?
                    .map(OrmRow::Postgres)
            }
            DriverPool::Custom(pool) => {
                sqlx::query_with::<Any, _>(sql, build_arguments(&statement.binds)?)
                    .fetch_optional(pool)
                    .await?
                    .map(OrmRow::Custom)
            }
        };
        row.as_ref().map(OrmRow::decode).transpose()
    }

    pub async fn fetch_one<T>(&self, statement: &Statement) -> Result<T>
    where
        T: OrmFromRow,
    {
        self.fetch_optional(statement)
            .await?
            .ok_or_else(|| Error::from(sqlx::Error::RowNotFound))
    }

    /// Starts a parameterized query whose SQL text is a developer-authored string literal.
    pub fn query(&self, sql: &'static str) -> SqlQuery<OrmRow> {
        SqlQuery::new(self.clone(), sql)
    }

    /// Starts a parameterized query mapped to a typed result.
    pub fn query_as<T>(&self, sql: &'static str) -> SqlQuery<T> {
        SqlQuery::new(self.clone(), sql)
    }

    pub async fn migrate(&self, migrations: &[crate::Migration<'_>]) -> Result<()> {
        self.execute(&Statement::from_sql(
            self.dialect(),
            "CREATE TABLE IF NOT EXISTS _afastorm_migrations (
                version TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
            Vec::new(),
        )?)
        .await?;

        for migration in migrations {
            let select = Statement::from_sql(
                self.dialect(),
                "SELECT version FROM _afastorm_migrations WHERE version = ?",
                vec![Value::String(migration.version.to_owned())],
            )?;
            let applied: Option<(String,)> = self.fetch_optional(&select).await?;
            if applied.is_some() {
                continue;
            }
            let mut transaction = self.begin().await?;
            for statement in migration.up {
                let statement = Statement::from_sql(self.dialect(), statement, Vec::new())?;
                transaction.execute(&statement).await?;
            }
            let insert = Statement::from_sql(
                self.dialect(),
                "INSERT INTO _afastorm_migrations (version, name) VALUES (?, ?)",
                vec![
                    Value::String(migration.version.to_owned()),
                    Value::String(migration.name.to_owned()),
                ],
            )?;
            transaction.execute(&insert).await?;
            transaction.commit().await?;
        }
        Ok(())
    }

    pub async fn migration_status(&self) -> Result<Vec<AppliedMigration>> {
        self.execute(&Statement::from_sql(
            self.dialect(),
            "CREATE TABLE IF NOT EXISTS _afastorm_migrations (
                version TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
            Vec::new(),
        )?)
        .await?;
        let rows: Vec<(String, String, String)> = self
            .fetch_all(&Statement::from_sql(
                self.dialect(),
                "SELECT version, name, applied_at FROM _afastorm_migrations ORDER BY version",
                Vec::new(),
            )?)
            .await?;
        Ok(rows
            .into_iter()
            .map(|(version, name, applied_at)| AppliedMigration {
                version,
                name,
                applied_at,
            })
            .collect())
    }

    pub async fn rollback(&self, version: &str, down: &[&str]) -> Result<bool> {
        let mut transaction = self.begin().await?;
        let select = Statement::from_sql(
            self.dialect(),
            "SELECT version FROM _afastorm_migrations WHERE version = ?",
            vec![Value::String(version.to_owned())],
        )?;
        let applied: Option<(String,)> = transaction.fetch_all(&select).await?.into_iter().next();
        if applied.is_none() {
            transaction.rollback().await?;
            return Ok(false);
        }
        for statement in down {
            let statement = Statement::from_sql(self.dialect(), statement, Vec::new())?;
            transaction.execute(&statement).await?;
        }
        let delete = Statement::from_sql(
            self.dialect(),
            "DELETE FROM _afastorm_migrations WHERE version = ?",
            vec![Value::String(version.to_owned())],
        )?;
        transaction.execute(&delete).await?;
        transaction.commit().await?;
        Ok(true)
    }
}

fn build_arguments(values: &[Value]) -> Result<AnyArguments> {
    let mut arguments = AnyArguments::default();
    for value in values {
        match value {
            Value::Bool(value) => arguments.add(*value),
            Value::I16(value) => arguments.add(*value),
            Value::I32(value) => arguments.add(*value),
            Value::I64(value) => arguments.add(*value),
            Value::F32(value) => arguments.add(*value),
            Value::F64(value) => arguments.add(*value),
            Value::String(value) => arguments.add(value.clone()),
            Value::Bytes(value) => arguments.add(value.clone()),
            Value::Json(value) => {
                let json = serde_json::to_string(value).map_err(|error| {
                    Error::Query(format!("could not serialize JSON query value: {error}"))
                })?;
                arguments.add(json)
            }
            #[cfg(feature = "uuid")]
            Value::Uuid(value) => arguments.add(value.to_string()),
            #[cfg(feature = "chrono")]
            Value::ChronoDate(value) => arguments.add(value.to_string()),
            #[cfg(feature = "chrono")]
            Value::ChronoTime(value) => arguments.add(value.to_string()),
            #[cfg(feature = "chrono")]
            Value::ChronoDateTime(value) => arguments.add(value.to_string()),
            #[cfg(feature = "chrono")]
            Value::ChronoDateTimeUtc(value) => arguments.add(value.to_rfc3339()),
            #[cfg(feature = "chrono")]
            Value::ChronoDateTimeFixed(value) => arguments.add(value.to_rfc3339()),
            #[cfg(feature = "time")]
            Value::TimeDate(value) => arguments.add(value.to_string()),
            #[cfg(feature = "time")]
            Value::TimeTime(value) => arguments.add(value.to_string()),
            #[cfg(feature = "time")]
            Value::TimePrimitiveDateTime(value) => arguments.add(value.to_string()),
            #[cfg(feature = "time")]
            Value::TimeOffsetDateTime(value) => arguments.add(value.to_string()),
            #[cfg(feature = "rust_decimal")]
            Value::Decimal(value) => arguments.add(value.to_string()),
            #[cfg(feature = "bigdecimal")]
            Value::BigDecimal(value) => arguments.add(value.to_string()),
            #[cfg(feature = "ipnetwork")]
            Value::IpNetwork(value) => arguments.add(value.to_string()),
            #[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
            Value::IpAddr(value) => arguments.add(value.to_string()),
            #[cfg(feature = "ipnet")]
            Value::IpNet(value) => arguments.add(value.to_string()),
            #[cfg(feature = "mac_address")]
            Value::MacAddress(value) => arguments.add(value.to_string()),
            #[cfg(feature = "bit-vec")]
            Value::BitVec(value) => arguments.add(value.to_bytes()),
            #[cfg(feature = "postgres")]
            Value::PostgresArray { text, is_null, .. }
            | Value::PostgresRange { text, is_null, .. } => {
                if *is_null {
                    arguments.add(Option::<String>::None)
                } else {
                    arguments.add(text.clone())
                }
            }
            Value::Null(_) => arguments.add(Option::<String>::None),
        }
        .map_err(|error| Error::Query(format!("could not bind query value: {error}")))?;
    }
    Ok(arguments)
}

#[cfg(feature = "postgres")]
fn add_postgres_array_null(arguments: &mut PgArguments, element_type: &str) -> Result<()> {
    let result = match element_type.to_ascii_uppercase().as_str() {
        "BOOL" | "BOOLEAN" => arguments.add(Option::<Vec<bool>>::None),
        "\"CHAR\"" | "CHAR" => arguments.add(Option::<Vec<i8>>::None),
        "INT2" | "SMALLINT" => arguments.add(Option::<Vec<i16>>::None),
        "INT4" | "INTEGER" => arguments.add(Option::<Vec<i32>>::None),
        "INT8" | "BIGINT" => arguments.add(Option::<Vec<i64>>::None),
        "FLOAT4" | "REAL" => arguments.add(Option::<Vec<f32>>::None),
        "FLOAT8" | "DOUBLE PRECISION" => arguments.add(Option::<Vec<f64>>::None),
        "TEXT" | "VARCHAR" => arguments.add(Option::<Vec<String>>::None),
        "JSON" | "JSONB" => arguments.add(Option::<Vec<serde_json::Value>>::None),
        "INTERVAL" => arguments.add(Option::<Vec<sqlx::postgres::types::PgInterval>>::None),
        #[cfg(feature = "uuid")]
        "UUID" => arguments.add(Option::<Vec<uuid::Uuid>>::None),
        #[cfg(feature = "chrono")]
        "DATE" => arguments.add(Option::<Vec<chrono::NaiveDate>>::None),
        #[cfg(feature = "chrono")]
        "TIME" => arguments.add(Option::<Vec<chrono::NaiveTime>>::None),
        #[cfg(feature = "chrono")]
        "TIMESTAMP" => arguments.add(Option::<Vec<chrono::NaiveDateTime>>::None),
        #[cfg(feature = "chrono")]
        "TIMESTAMPTZ" => arguments.add(Option::<Vec<chrono::DateTime<chrono::Utc>>>::None),
        #[cfg(all(feature = "time", not(feature = "chrono")))]
        "DATE" => arguments.add(Option::<Vec<time::Date>>::None),
        #[cfg(all(feature = "time", not(feature = "chrono")))]
        "TIME" => arguments.add(Option::<Vec<time::Time>>::None),
        #[cfg(all(feature = "time", not(feature = "chrono")))]
        "TIMESTAMP" => arguments.add(Option::<Vec<time::PrimitiveDateTime>>::None),
        #[cfg(all(feature = "time", not(feature = "chrono")))]
        "TIMESTAMPTZ" => arguments.add(Option::<Vec<time::OffsetDateTime>>::None),
        #[cfg(feature = "rust_decimal")]
        "NUMERIC" => arguments.add(Option::<Vec<rust_decimal::Decimal>>::None),
        #[cfg(all(feature = "bigdecimal", not(feature = "rust_decimal")))]
        "NUMERIC" => arguments.add(Option::<Vec<bigdecimal::BigDecimal>>::None),
        #[cfg(feature = "ipnetwork")]
        "INET" | "CIDR" => arguments.add(Option::<Vec<ipnetwork::IpNetwork>>::None),
        #[cfg(all(feature = "ipnet", not(feature = "ipnetwork")))]
        "INET" | "CIDR" => arguments.add(Option::<Vec<ipnet::IpNet>>::None),
        #[cfg(feature = "mac_address")]
        "MACADDR" => arguments.add(Option::<Vec<mac_address::MacAddress>>::None),
        #[cfg(feature = "bit-vec")]
        "BIT" | "BIT VARYING" | "VARBIT" => arguments.add(Option::<Vec<bit_vec::BitVec>>::None),
        _ => {
            return Err(Error::UnsupportedFieldType("PostgreSQL array null element"));
        }
    };
    result.map_err(|error| Error::Query(format!("could not bind null PostgreSQL array: {error}")))
}

#[cfg(feature = "postgres")]
fn add_postgres_range_null(arguments: &mut PgArguments, range_type: &str) -> Result<()> {
    use sqlx::postgres::types::PgRange;

    let result = match range_type.to_ascii_uppercase().as_str() {
        "INT4RANGE" => arguments.add(Option::<PgRange<i32>>::None),
        "INT8RANGE" => arguments.add(Option::<PgRange<i64>>::None),
        #[cfg(feature = "chrono")]
        "DATERANGE" => arguments.add(Option::<PgRange<chrono::NaiveDate>>::None),
        #[cfg(feature = "chrono")]
        "TSRANGE" => arguments.add(Option::<PgRange<chrono::NaiveDateTime>>::None),
        #[cfg(feature = "chrono")]
        "TSTZRANGE" => arguments.add(Option::<PgRange<chrono::DateTime<chrono::Utc>>>::None),
        #[cfg(all(feature = "time", not(feature = "chrono")))]
        "DATERANGE" => arguments.add(Option::<PgRange<time::Date>>::None),
        #[cfg(all(feature = "time", not(feature = "chrono")))]
        "TSRANGE" => arguments.add(Option::<PgRange<time::PrimitiveDateTime>>::None),
        #[cfg(all(feature = "time", not(feature = "chrono")))]
        "TSTZRANGE" => arguments.add(Option::<PgRange<time::OffsetDateTime>>::None),
        #[cfg(feature = "rust_decimal")]
        "NUMRANGE" => arguments.add(Option::<PgRange<rust_decimal::Decimal>>::None),
        #[cfg(all(feature = "bigdecimal", not(feature = "rust_decimal")))]
        "NUMRANGE" => arguments.add(Option::<PgRange<bigdecimal::BigDecimal>>::None),
        _ => return Err(Error::UnsupportedFieldType("PostgreSQL range null")),
    };
    result.map_err(|error| Error::Query(format!("could not bind null PostgreSQL range: {error}")))
}

#[cfg(feature = "sqlite")]
fn add_sqlite_null(arguments: &mut SqliteArguments, field_type: crate::FieldType) -> Result<()> {
    let result = match field_type {
        crate::FieldType::Bool => arguments.add(Option::<bool>::None),
        crate::FieldType::I16 => arguments.add(Option::<i16>::None),
        crate::FieldType::I32 => arguments.add(Option::<i32>::None),
        crate::FieldType::I64 => arguments.add(Option::<i64>::None),
        crate::FieldType::F32 => arguments.add(Option::<f32>::None),
        crate::FieldType::F64 => arguments.add(Option::<f64>::None),
        crate::FieldType::Bytes => arguments.add(Option::<Vec<u8>>::None),
        crate::FieldType::PostgresArray | crate::FieldType::PostgresRange => {
            arguments.add(Option::<String>::None)
        }
        _ => arguments.add(Option::<String>::None),
    };
    result.map_err(|error| Error::Query(format!("could not bind null query value: {error}")))
}

#[cfg(feature = "postgres")]
fn add_postgres_null(arguments: &mut PgArguments, field_type: crate::FieldType) -> Result<()> {
    use crate::FieldType;

    let result = match field_type {
        FieldType::Bool => arguments.add(Option::<bool>::None),
        FieldType::I16 => arguments.add(Option::<i16>::None),
        FieldType::I32 => arguments.add(Option::<i32>::None),
        FieldType::I64 => arguments.add(Option::<i64>::None),
        FieldType::F32 => arguments.add(Option::<f32>::None),
        FieldType::F64 => arguments.add(Option::<f64>::None),
        FieldType::String => arguments.add(Option::<String>::None),
        FieldType::Bytes => arguments.add(Option::<Vec<u8>>::None),
        FieldType::Json => arguments.add(Option::<sqlx::types::Json<serde_json::Value>>::None),
        #[cfg(feature = "uuid")]
        FieldType::Uuid => arguments.add(Option::<uuid::Uuid>::None),
        #[cfg(not(feature = "uuid"))]
        FieldType::Uuid => arguments.add(Option::<String>::None),
        #[cfg(feature = "chrono")]
        FieldType::Date => arguments.add(Option::<chrono::NaiveDate>::None),
        #[cfg(all(feature = "time", not(feature = "chrono")))]
        FieldType::Date => arguments.add(Option::<time::Date>::None),
        #[cfg(feature = "chrono")]
        FieldType::Time => arguments.add(Option::<chrono::NaiveTime>::None),
        #[cfg(all(feature = "time", not(feature = "chrono")))]
        FieldType::Time => arguments.add(Option::<time::Time>::None),
        #[cfg(feature = "chrono")]
        FieldType::Timestamp => arguments.add(Option::<chrono::NaiveDateTime>::None),
        #[cfg(all(feature = "time", not(feature = "chrono")))]
        FieldType::Timestamp => arguments.add(Option::<time::PrimitiveDateTime>::None),
        #[cfg(feature = "chrono")]
        FieldType::TimestampTz => arguments.add(Option::<chrono::DateTime<chrono::Utc>>::None),
        #[cfg(all(feature = "time", not(feature = "chrono")))]
        FieldType::TimestampTz => arguments.add(Option::<time::OffsetDateTime>::None),
        #[cfg(not(any(feature = "chrono", feature = "time")))]
        FieldType::Date | FieldType::Time | FieldType::Timestamp | FieldType::TimestampTz => {
            arguments.add(Option::<String>::None)
        }
        #[cfg(feature = "rust_decimal")]
        FieldType::Numeric => arguments.add(Option::<rust_decimal::Decimal>::None),
        #[cfg(all(feature = "bigdecimal", not(feature = "rust_decimal")))]
        FieldType::Numeric => arguments.add(Option::<bigdecimal::BigDecimal>::None),
        #[cfg(not(any(feature = "rust_decimal", feature = "bigdecimal")))]
        FieldType::Numeric => arguments.add(Option::<String>::None),
        #[cfg(feature = "bigdecimal")]
        FieldType::BigNumeric => arguments.add(Option::<bigdecimal::BigDecimal>::None),
        #[cfg(all(feature = "rust_decimal", not(feature = "bigdecimal")))]
        FieldType::BigNumeric => arguments.add(Option::<rust_decimal::Decimal>::None),
        #[cfg(not(any(feature = "rust_decimal", feature = "bigdecimal")))]
        FieldType::BigNumeric => arguments.add(Option::<String>::None),
        #[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
        FieldType::IpAddr => arguments.add(Option::<std::net::IpAddr>::None),
        #[cfg(not(any(feature = "ipnetwork", feature = "ipnet")))]
        FieldType::IpAddr => arguments.add(Option::<String>::None),
        #[cfg(feature = "ipnetwork")]
        FieldType::IpNetwork => arguments.add(Option::<ipnetwork::IpNetwork>::None),
        #[cfg(not(feature = "ipnetwork"))]
        FieldType::IpNetwork => arguments.add(Option::<String>::None),
        #[cfg(feature = "ipnet")]
        FieldType::IpNet => arguments.add(Option::<ipnet::IpNet>::None),
        #[cfg(not(feature = "ipnet"))]
        FieldType::IpNet => arguments.add(Option::<String>::None),
        #[cfg(feature = "mac_address")]
        FieldType::MacAddress => arguments.add(Option::<mac_address::MacAddress>::None),
        #[cfg(not(feature = "mac_address"))]
        FieldType::MacAddress => arguments.add(Option::<String>::None),
        #[cfg(feature = "bit-vec")]
        FieldType::BitVec => arguments.add(Option::<bit_vec::BitVec>::None),
        #[cfg(not(feature = "bit-vec"))]
        FieldType::BitVec => arguments.add(Option::<String>::None),
        FieldType::PostgresArray | FieldType::PostgresRange => {
            arguments.add(Option::<String>::None)
        }
    };
    result.map_err(|error| Error::Query(format!("could not bind null query value: {error}")))
}

#[cfg(feature = "sqlite")]
fn build_sqlite_arguments(values: &[Value]) -> Result<SqliteArguments> {
    let mut arguments = SqliteArguments::default();
    for value in values {
        let result = match value {
            Value::Bool(value) => arguments.add(*value),
            Value::I16(value) => arguments.add(*value),
            Value::I32(value) => arguments.add(*value),
            Value::I64(value) => arguments.add(*value),
            Value::F32(value) => arguments.add(*value),
            Value::F64(value) => arguments.add(*value),
            Value::String(value) => arguments.add(value.clone()),
            Value::Bytes(value) => arguments.add(value.clone()),
            Value::Json(value) => arguments.add(serde_json::to_string(value).map_err(|error| {
                Error::Query(format!("could not serialize JSON query value: {error}"))
            })?),
            #[cfg(feature = "uuid")]
            Value::Uuid(value) => arguments.add(*value),
            #[cfg(feature = "chrono")]
            Value::ChronoDate(value) => arguments.add(*value),
            #[cfg(feature = "chrono")]
            Value::ChronoTime(value) => arguments.add(*value),
            #[cfg(feature = "chrono")]
            Value::ChronoDateTime(value) => arguments.add(*value),
            #[cfg(feature = "chrono")]
            Value::ChronoDateTimeUtc(value) => arguments.add(*value),
            #[cfg(feature = "chrono")]
            Value::ChronoDateTimeFixed(value) => arguments.add(*value),
            #[cfg(feature = "time")]
            Value::TimeDate(value) => arguments.add(*value),
            #[cfg(feature = "time")]
            Value::TimeTime(value) => arguments.add(*value),
            #[cfg(feature = "time")]
            Value::TimePrimitiveDateTime(value) => arguments.add(*value),
            #[cfg(feature = "time")]
            Value::TimeOffsetDateTime(value) => arguments.add(*value),
            #[cfg(feature = "rust_decimal")]
            Value::Decimal(value) => arguments.add(value.to_string()),
            #[cfg(feature = "bigdecimal")]
            Value::BigDecimal(value) => arguments.add(value.to_string()),
            #[cfg(feature = "ipnetwork")]
            Value::IpNetwork(value) => arguments.add(value.to_string()),
            #[cfg(feature = "ipnet")]
            Value::IpNet(value) => arguments.add(value.to_string()),
            #[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
            Value::IpAddr(value) => arguments.add(value.to_string()),
            #[cfg(feature = "mac_address")]
            Value::MacAddress(value) => arguments.add(value.to_string()),
            #[cfg(feature = "bit-vec")]
            Value::BitVec(value) => arguments.add(
                value
                    .iter()
                    .map(|bit| if bit { '1' } else { '0' })
                    .collect::<String>(),
            ),
            #[cfg(feature = "postgres")]
            Value::PostgresArray { text, is_null, .. }
            | Value::PostgresRange { text, is_null, .. } => {
                if *is_null {
                    arguments.add(Option::<String>::None)
                } else {
                    arguments.add(text.clone())
                }
            }
            Value::Null(field_type) => Ok(add_sqlite_null(&mut arguments, *field_type)?),
        };
        result.map_err(|error| Error::Query(format!("could not bind query value: {error}")))?;
    }
    Ok(arguments)
}

#[cfg(feature = "postgres")]
fn build_postgres_arguments(values: &[Value]) -> Result<PgArguments> {
    let mut arguments = PgArguments::default();
    for value in values {
        let result = match value {
            Value::Bool(value) => arguments.add(*value),
            Value::I16(value) => arguments.add(*value),
            Value::I32(value) => arguments.add(*value),
            Value::I64(value) => arguments.add(*value),
            Value::F32(value) => arguments.add(*value),
            Value::F64(value) => arguments.add(*value),
            Value::String(value) => arguments.add(value.clone()),
            Value::Bytes(value) => arguments.add(value.clone()),
            Value::Json(value) => arguments.add(sqlx::types::Json(value.clone())),
            #[cfg(feature = "uuid")]
            Value::Uuid(value) => arguments.add(*value),
            #[cfg(feature = "chrono")]
            Value::ChronoDate(value) => arguments.add(*value),
            #[cfg(feature = "chrono")]
            Value::ChronoTime(value) => arguments.add(*value),
            #[cfg(feature = "chrono")]
            Value::ChronoDateTime(value) => arguments.add(*value),
            #[cfg(feature = "chrono")]
            Value::ChronoDateTimeUtc(value) => arguments.add(*value),
            #[cfg(feature = "chrono")]
            Value::ChronoDateTimeFixed(value) => arguments.add(*value),
            #[cfg(feature = "time")]
            Value::TimeDate(value) => arguments.add(*value),
            #[cfg(feature = "time")]
            Value::TimeTime(value) => arguments.add(*value),
            #[cfg(feature = "time")]
            Value::TimePrimitiveDateTime(value) => arguments.add(*value),
            #[cfg(feature = "time")]
            Value::TimeOffsetDateTime(value) => arguments.add(*value),
            #[cfg(feature = "rust_decimal")]
            Value::Decimal(value) => arguments.add(*value),
            #[cfg(feature = "bigdecimal")]
            Value::BigDecimal(value) => arguments.add(value.clone()),
            #[cfg(feature = "ipnetwork")]
            Value::IpNetwork(value) => arguments.add(*value),
            #[cfg(feature = "ipnet")]
            Value::IpNet(value) => arguments.add(*value),
            #[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
            Value::IpAddr(value) => arguments.add(*value),
            #[cfg(feature = "mac_address")]
            Value::MacAddress(value) => arguments.add(*value),
            #[cfg(feature = "bit-vec")]
            Value::BitVec(value) => arguments.add(value.clone()),
            #[cfg(feature = "postgres")]
            Value::PostgresArray {
                element_type,
                text,
                is_null,
            } => {
                if *is_null {
                    Ok(add_postgres_array_null(&mut arguments, element_type)?)
                } else {
                    arguments.add(text.clone())
                }
            }
            #[cfg(feature = "postgres")]
            Value::PostgresRange {
                range_type,
                text,
                is_null,
            } => {
                if *is_null {
                    Ok(add_postgres_range_null(&mut arguments, range_type)?)
                } else {
                    arguments.add(text.clone())
                }
            }
            Value::Null(field_type) => Ok(add_postgres_null(&mut arguments, *field_type)?),
        };
        result.map_err(|error| Error::Query(format!("could not bind query value: {error}")))?;
    }
    Ok(arguments)
}

#[derive(Clone, Copy, Debug)]
pub struct Migration<'a> {
    pub version: &'a str,
    pub name: &'a str,
    pub up: &'a [&'a str],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppliedMigration {
    pub version: String,
    pub name: String,
    pub applied_at: String,
}

pub struct Repository<M> {
    orm: Orm,
    _model: PhantomData<fn() -> M>,
}

pub struct OrmTransaction {
    transaction: Option<TransactionKind>,
    dialect: Arc<dyn Dialect>,
    registry: ModelRegistry,
}

enum TransactionKind {
    #[cfg(feature = "sqlite")]
    Sqlite(Transaction<'static, Sqlite>),
    #[cfg(feature = "postgres")]
    Postgres(Transaction<'static, Postgres>),
    Custom(Transaction<'static, Any>),
}

impl OrmTransaction {
    pub fn dialect(&self) -> &dyn Dialect {
        self.dialect.as_ref()
    }

    pub fn repo<M: Model>(&mut self) -> Result<TransactionRepository<'_, M>> {
        self.registry.require::<M>()?;
        Ok(TransactionRepository {
            transaction: self,
            _model: PhantomData,
        })
    }

    pub async fn execute(&mut self, statement: &Statement) -> Result<QueryResult> {
        let transaction = self
            .transaction
            .as_mut()
            .ok_or_else(|| Error::Query("transaction is already completed".to_owned()))?;
        let sql = AssertSqlSafe(statement.sql.as_str());
        match transaction {
            #[cfg(feature = "sqlite")]
            TransactionKind::Sqlite(transaction) => {
                let result =
                    sqlx::query_with::<Sqlite, _>(sql, build_sqlite_arguments(&statement.binds)?)
                        .execute(&mut **transaction)
                        .await?;
                Ok(QueryResult {
                    rows_affected: result.rows_affected(),
                    last_insert_id: Some(result.last_insert_rowid()),
                })
            }
            #[cfg(feature = "postgres")]
            TransactionKind::Postgres(transaction) => {
                let result = sqlx::query_with::<Postgres, _>(
                    sql,
                    build_postgres_arguments(&statement.binds)?,
                )
                .execute(&mut **transaction)
                .await?;
                Ok(QueryResult {
                    rows_affected: result.rows_affected(),
                    last_insert_id: None,
                })
            }
            TransactionKind::Custom(transaction) => {
                let result = sqlx::query_with::<Any, _>(sql, build_arguments(&statement.binds)?)
                    .execute(&mut **transaction)
                    .await?;
                Ok(QueryResult {
                    rows_affected: result.rows_affected(),
                    last_insert_id: result.last_insert_id(),
                })
            }
        }
    }

    pub async fn fetch_rows(&mut self, statement: &Statement) -> Result<Vec<OrmRow>> {
        let transaction = self
            .transaction
            .as_mut()
            .ok_or_else(|| Error::Query("transaction is already completed".to_owned()))?;
        let sql = AssertSqlSafe(statement.sql.as_str());
        match transaction {
            #[cfg(feature = "sqlite")]
            TransactionKind::Sqlite(transaction) => Ok(sqlx::query_with::<Sqlite, _>(
                sql,
                build_sqlite_arguments(&statement.binds)?,
            )
            .fetch_all(&mut **transaction)
            .await?
            .into_iter()
            .map(OrmRow::Sqlite)
            .collect()),
            #[cfg(feature = "postgres")]
            TransactionKind::Postgres(transaction) => Ok(sqlx::query_with::<Postgres, _>(
                sql,
                build_postgres_arguments(&statement.binds)?,
            )
            .fetch_all(&mut **transaction)
            .await?
            .into_iter()
            .map(OrmRow::Postgres)
            .collect()),
            TransactionKind::Custom(transaction) => Ok(sqlx::query_with::<Any, _>(
                sql,
                build_arguments(&statement.binds)?,
            )
            .fetch_all(&mut **transaction)
            .await?
            .into_iter()
            .map(OrmRow::Custom)
            .collect()),
        }
    }

    pub async fn fetch_all<T>(&mut self, statement: &Statement) -> Result<Vec<T>>
    where
        T: OrmFromRow,
    {
        self.fetch_rows(statement)
            .await?
            .iter()
            .map(OrmRow::decode)
            .collect()
    }

    pub async fn fetch_one<T>(&mut self, statement: &Statement) -> Result<T>
    where
        T: OrmFromRow,
    {
        self.fetch_all(statement)
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| Error::from(sqlx::Error::RowNotFound))
    }

    pub async fn commit(mut self) -> Result<()> {
        match self
            .transaction
            .take()
            .ok_or_else(|| Error::Query("transaction is already completed".to_owned()))?
        {
            #[cfg(feature = "sqlite")]
            TransactionKind::Sqlite(transaction) => transaction.commit().await?,
            #[cfg(feature = "postgres")]
            TransactionKind::Postgres(transaction) => transaction.commit().await?,
            TransactionKind::Custom(transaction) => transaction.commit().await?,
        }
        Ok(())
    }

    pub async fn rollback(mut self) -> Result<()> {
        match self
            .transaction
            .take()
            .ok_or_else(|| Error::Query("transaction is already completed".to_owned()))?
        {
            #[cfg(feature = "sqlite")]
            TransactionKind::Sqlite(transaction) => transaction.rollback().await?,
            #[cfg(feature = "postgres")]
            TransactionKind::Postgres(transaction) => transaction.rollback().await?,
            TransactionKind::Custom(transaction) => transaction.rollback().await?,
        }
        Ok(())
    }
}

pub struct TransactionRepository<'a, M> {
    transaction: &'a mut OrmTransaction,
    _model: PhantomData<fn() -> M>,
}

impl<M> TransactionRepository<'_, M>
where
    M: Model,
{
    pub async fn insert(&mut self, model: &mut M) -> Result<u64> {
        model.initialize();
        let statement = insert_statement(self.transaction.dialect(), &M::INFO, &model.values())?;
        if model.generated_primary_key() {
            let row = self.transaction.fetch_one::<(i64,)>(&statement).await?;
            model.set_generated_primary_key(row.0);
            Ok(1)
        } else {
            Ok(self.transaction.execute(&statement).await?.rows_affected)
        }
    }

    pub async fn save(&mut self, model: &mut M) -> Result<u64> {
        if M::INFO.primary_key.is_none() {
            return Err(Error::MissingPrimaryKey);
        }
        if model.primary_key_value().is_none() {
            return self.insert(model).await;
        }
        self.update(model, model.version_value()).await
    }

    pub async fn update(&mut self, model: &mut M, expected_version: Option<i64>) -> Result<u64> {
        let expected_version = expected_version.or(model.version_value());
        let statement = update_statement(
            self.transaction.dialect(),
            &M::INFO,
            &model.values(),
            model.primary_key_value().ok_or(Error::MissingPrimaryKey)?,
            expected_version,
        )?;
        let result = self.transaction.execute(&statement).await?;
        if result.rows_affected == 0 && expected_version.is_some() {
            return Err(Error::OptimisticLock);
        }
        if result.rows_affected > 0 && M::INFO.version_field.is_some() {
            model.increment_version();
        }
        Ok(result.rows_affected)
    }

    pub async fn delete(&mut self, id: impl crate::IntoValue) -> Result<u64> {
        let statement =
            delete_statement(self.transaction.dialect(), &M::INFO, id.into_value(), None)?;
        Ok(self.transaction.execute(&statement).await?.rows_affected)
    }

    pub async fn delete_where(&mut self, condition: crate::Condition) -> Result<u64> {
        let dialect = self.transaction.dialect();
        let table = dialect.quote_identifier(M::INFO.table_name)?;
        let mut binds = Vec::new();
        let condition = condition.render(dialect, &mut binds)?;
        let statement = Statement {
            sql: format!("DELETE FROM {table} WHERE {condition}"),
            binds,
        };
        Ok(self.transaction.execute(&statement).await?.rows_affected)
    }

    pub async fn delete_versioned(
        &mut self,
        id: impl crate::IntoValue,
        expected_version: i64,
    ) -> Result<u64> {
        let statement = delete_statement(
            self.transaction.dialect(),
            &M::INFO,
            id.into_value(),
            Some(expected_version),
        )?;
        let result = self.transaction.execute(&statement).await?;
        if result.rows_affected == 0 {
            return Err(Error::OptimisticLock);
        }
        Ok(result.rows_affected)
    }

    pub async fn force_delete(&mut self, id: impl crate::IntoValue) -> Result<u64> {
        let mut info = M::INFO;
        info.soft_delete_field = None;
        let statement = delete_statement(self.transaction.dialect(), &info, id.into_value(), None)?;
        Ok(self.transaction.execute(&statement).await?.rows_affected)
    }

    pub async fn restore(&mut self, id: impl crate::IntoValue) -> Result<u64> {
        self.restore_inner(id.into_value(), None).await
    }

    pub async fn restore_versioned(
        &mut self,
        id: impl crate::IntoValue,
        expected_version: i64,
    ) -> Result<u64> {
        self.restore_inner(id.into_value(), Some(expected_version))
            .await
    }

    async fn restore_inner(&mut self, id: Value, expected_version: Option<i64>) -> Result<u64> {
        let soft_delete = M::INFO.soft_delete_field.ok_or_else(|| {
            Error::Query("restore requires a model with a soft-delete field".to_owned())
        })?;
        let primary_key = M::INFO.primary_key.ok_or(Error::MissingPrimaryKey)?;
        let dialect = self.transaction.dialect();
        let table = dialect.quote_identifier(M::INFO.table_name)?;
        let soft_delete = dialect.quote_identifier(soft_delete)?;
        let primary_key = dialect.quote_identifier(primary_key)?;
        let mut assignments = vec![format!("{soft_delete} = NULL")];
        if let Some(version) = M::INFO.version_field {
            let version = dialect.quote_identifier(version)?;
            assignments.push(format!("{version} = {version} + 1"));
        }
        let mut binds = vec![id];
        let mut where_clause = format!("{primary_key} = {}", dialect.placeholder(1));
        if let (Some(version_column), Some(expected)) = (M::INFO.version_field, expected_version) {
            binds.push(Value::I64(expected));
            where_clause.push_str(&format!(
                " AND {} = {}",
                dialect.quote_identifier(version_column)?,
                dialect.placeholder(binds.len())
            ));
        }
        let statement = Statement {
            sql: format!(
                "UPDATE {table} SET {} WHERE {where_clause} AND {soft_delete} IS NOT NULL",
                assignments.join(", ")
            ),
            binds,
        };
        let result = self.transaction.execute(&statement).await?;
        if result.rows_affected == 0 && expected_version.is_some() {
            return Err(Error::OptimisticLock);
        }
        Ok(result.rows_affected)
    }

    pub fn query(&self) -> crate::SelectBuilder<'_> {
        let mut query = crate::SelectBuilder::from(self.transaction.dialect(), M::INFO.table_name)
            .with_model_fields(M::INFO.fields);
        if let Some(soft_delete) = M::INFO.soft_delete_field {
            query = query.filter(crate::Field::new(soft_delete).is_null());
        }
        query
    }

    pub async fn count(&mut self) -> Result<i64> {
        self.count_inner(None).await
    }

    pub async fn count_where(&mut self, condition: crate::Condition) -> Result<i64> {
        self.count_inner(Some(condition)).await
    }

    async fn count_inner(&mut self, condition: Option<crate::Condition>) -> Result<i64> {
        let dialect = self.transaction.dialect();
        let table = dialect.quote_identifier(M::INFO.table_name)?;
        let mut statement = Statement {
            sql: format!("SELECT COUNT(*) FROM {table}"),
            binds: Vec::new(),
        };
        let mut conditions = Vec::new();
        if let Some(soft_delete) = M::INFO.soft_delete_field {
            conditions.push(
                crate::Field::new(soft_delete)
                    .is_null()
                    .render(dialect, &mut statement.binds)?,
            );
        }
        if let Some(condition) = condition {
            conditions.push(condition.render(dialect, &mut statement.binds)?);
        }
        if !conditions.is_empty() {
            statement.sql.push_str(" WHERE ");
            statement.sql.push_str(&conditions.join(" AND "));
        }
        let row: (i64,) = self.transaction.fetch_one(&statement).await?;
        Ok(row.0)
    }

    pub async fn fetch_all(&mut self, statement: &Statement) -> Result<Vec<M>> {
        self.transaction
            .fetch_rows(statement)
            .await?
            .iter()
            .map(M::from_orm_row)
            .collect()
    }

    pub async fn all(&mut self) -> Result<Vec<M>> {
        let statement = self.query().build()?;
        self.fetch_all(&statement).await
    }

    pub async fn find_by_id(&mut self, id: impl crate::IntoValue) -> Result<Option<M>> {
        let primary_key = M::INFO.primary_key.ok_or(Error::MissingPrimaryKey)?;
        let statement = self
            .query()
            .filter(crate::Field::new(primary_key).eq(id))
            .build()?;
        Ok(self.fetch_all(&statement).await?.into_iter().next())
    }

    pub async fn first_where(&mut self, condition: crate::Condition) -> Result<Option<M>> {
        let statement = self.query().filter(condition).limit(1).build()?;
        Ok(self.fetch_all(&statement).await?.into_iter().next())
    }
}

pub struct SqlQuery<T> {
    orm: Orm,
    sql: &'static str,
    binds: Vec<Value>,
    _result: PhantomData<fn() -> T>,
}

impl<T> SqlQuery<T> {
    fn new(orm: Orm, sql: &'static str) -> Self {
        Self {
            orm,
            sql,
            binds: Vec::new(),
            _result: PhantomData,
        }
    }

    pub fn bind(mut self, value: impl crate::IntoValue) -> Self {
        self.binds.push(value.into_value());
        self
    }

    fn statement(&self) -> Result<Statement> {
        Statement::from_sql(self.orm.dialect(), self.sql, self.binds.clone())
    }

    pub async fn execute(self) -> Result<QueryResult> {
        let statement = self.statement()?;
        self.orm.execute(&statement).await
    }
}

impl<T> SqlQuery<T>
where
    T: OrmFromRow,
{
    pub async fn fetch_one(self) -> Result<T> {
        let statement = self.statement()?;
        self.orm.fetch_one(&statement).await
    }

    pub async fn fetch_optional(self) -> Result<Option<T>> {
        let statement = self.statement()?;
        self.orm.fetch_optional(&statement).await
    }

    pub async fn fetch_all(self) -> Result<Vec<T>> {
        let statement = self.statement()?;
        self.orm.fetch_all(&statement).await
    }
}

impl<M> Repository<M>
where
    M: Model,
{
    pub async fn create_table(&self) -> Result<()> {
        self.orm
            .execute(&build_create_table(self.orm.dialect(), &M::INFO)?)
            .await?;
        Ok(())
    }

    pub async fn insert(&self, model: &mut M) -> Result<u64> {
        model.initialize();
        let statement = insert_statement(self.orm.dialect(), &M::INFO, &model.values())?;
        let is_generated_id = model.generated_primary_key();
        if is_generated_id {
            let row = self.orm.fetch_one::<(i64,)>(&statement).await?;
            model.set_generated_primary_key(row.0);
            Ok(1)
        } else {
            Ok(self.orm.execute(&statement).await?.rows_affected)
        }
    }

    pub async fn save(&self, model: &mut M) -> Result<u64> {
        if M::INFO.primary_key.is_none() {
            return Err(Error::MissingPrimaryKey);
        }
        if model.primary_key_value().is_none() {
            return self.insert(model).await;
        }
        self.update(model, model.version_value()).await
    }

    pub async fn update(&self, model: &mut M, expected_version: Option<i64>) -> Result<u64> {
        let expected_version = expected_version.or(model.version_value());
        let statement = update_statement(
            self.orm.dialect(),
            &M::INFO,
            &model.values(),
            model.primary_key_value().ok_or(Error::MissingPrimaryKey)?,
            expected_version,
        )?;
        let result = self.orm.execute(&statement).await?;
        if result.rows_affected == 0 && expected_version.is_some() {
            return Err(Error::OptimisticLock);
        }
        if result.rows_affected > 0 && M::INFO.version_field.is_some() {
            model.increment_version();
        }
        Ok(result.rows_affected)
    }

    pub async fn delete(&self, id: impl crate::IntoValue) -> Result<u64> {
        let statement = delete_statement(self.orm.dialect(), &M::INFO, id.into_value(), None)?;
        Ok(self.orm.execute(&statement).await?.rows_affected)
    }

    pub async fn delete_where(&self, condition: crate::Condition) -> Result<u64> {
        let dialect = self.orm.dialect();
        let table = dialect.quote_identifier(M::INFO.table_name)?;
        let mut binds = Vec::new();
        let condition = condition.render(dialect, &mut binds)?;
        let statement = Statement {
            sql: format!("DELETE FROM {table} WHERE {condition}"),
            binds,
        };
        Ok(self.orm.execute(&statement).await?.rows_affected)
    }

    pub async fn delete_versioned(
        &self,
        id: impl crate::IntoValue,
        expected_version: i64,
    ) -> Result<u64> {
        let statement = delete_statement(
            self.orm.dialect(),
            &M::INFO,
            id.into_value(),
            Some(expected_version),
        )?;
        let result = self.orm.execute(&statement).await?;
        if result.rows_affected == 0 {
            return Err(Error::OptimisticLock);
        }
        Ok(result.rows_affected)
    }

    pub async fn force_delete(&self, id: impl crate::IntoValue) -> Result<u64> {
        let mut info = M::INFO;
        info.soft_delete_field = None;
        let statement = delete_statement(self.orm.dialect(), &info, id.into_value(), None)?;
        Ok(self.orm.execute(&statement).await?.rows_affected)
    }

    pub async fn restore(&self, id: impl crate::IntoValue) -> Result<u64> {
        self.restore_inner(id.into_value(), None).await
    }

    pub async fn restore_versioned(
        &self,
        id: impl crate::IntoValue,
        expected_version: i64,
    ) -> Result<u64> {
        self.restore_inner(id.into_value(), Some(expected_version))
            .await
    }

    async fn restore_inner(&self, id: Value, expected_version: Option<i64>) -> Result<u64> {
        let soft_delete = M::INFO.soft_delete_field.ok_or_else(|| {
            Error::Query("restore requires a model with a soft-delete field".to_owned())
        })?;
        let primary_key = M::INFO.primary_key.ok_or(Error::MissingPrimaryKey)?;
        let table = self.orm.dialect().quote_identifier(M::INFO.table_name)?;
        let soft_delete = self.orm.dialect().quote_identifier(soft_delete)?;
        let primary_key = self.orm.dialect().quote_identifier(primary_key)?;
        let mut assignments = vec![format!("{soft_delete} = NULL")];
        if let Some(version) = M::INFO.version_field {
            let version = self.orm.dialect().quote_identifier(version)?;
            assignments.push(format!("{version} = {version} + 1"));
        }
        let mut binds = vec![id];
        let mut where_clause = format!("{primary_key} = {}", self.orm.dialect().placeholder(1));
        if let (Some(version_column), Some(expected)) = (M::INFO.version_field, expected_version) {
            binds.push(Value::I64(expected));
            where_clause.push_str(&format!(
                " AND {} = {}",
                self.orm.dialect().quote_identifier(version_column)?,
                self.orm.dialect().placeholder(binds.len())
            ));
        }
        let statement = Statement {
            sql: format!(
                "UPDATE {table} SET {} WHERE {where_clause} AND {soft_delete} IS NOT NULL",
                assignments.join(", ")
            ),
            binds,
        };
        let result = self.orm.execute(&statement).await?;
        if result.rows_affected == 0 && expected_version.is_some() {
            return Err(Error::OptimisticLock);
        }
        Ok(result.rows_affected)
    }

    pub fn query(&self) -> crate::SelectBuilder<'_> {
        let mut query = crate::SelectBuilder::from(self.orm.dialect(), M::INFO.table_name)
            .with_model_fields(M::INFO.fields);
        if let Some(soft_delete) = M::INFO.soft_delete_field {
            query = query.filter(crate::Field::new(soft_delete).is_null());
        }
        query
    }
}

impl<M> Repository<M>
where
    M: Model,
{
    pub async fn count(&self) -> Result<i64> {
        self.count_inner(None).await
    }

    pub async fn count_where(&self, condition: crate::Condition) -> Result<i64> {
        self.count_inner(Some(condition)).await
    }

    async fn count_inner(&self, condition: Option<crate::Condition>) -> Result<i64> {
        let dialect = self.orm.dialect();
        let table = dialect.quote_identifier(M::INFO.table_name)?;
        let mut statement = Statement {
            sql: format!("SELECT COUNT(*) FROM {table}"),
            binds: Vec::new(),
        };
        let mut conditions = Vec::new();
        if let Some(soft_delete) = M::INFO.soft_delete_field {
            conditions.push(
                crate::Field::new(soft_delete)
                    .is_null()
                    .render(dialect, &mut statement.binds)?,
            );
        }
        if let Some(condition) = condition {
            conditions.push(condition.render(dialect, &mut statement.binds)?);
        }
        if !conditions.is_empty() {
            statement.sql.push_str(" WHERE ");
            statement.sql.push_str(&conditions.join(" AND "));
        }
        let row: (i64,) = self.orm.fetch_one(&statement).await?;
        Ok(row.0)
    }

    pub async fn fetch_all(&self, statement: &Statement) -> Result<Vec<M>> {
        self.orm
            .fetch_rows(statement)
            .await?
            .iter()
            .map(M::from_orm_row)
            .collect()
    }

    pub async fn all(&self) -> Result<Vec<M>> {
        self.fetch_all(&self.query().build()?).await
    }

    pub async fn find_by_id(&self, id: impl crate::IntoValue) -> Result<Option<M>> {
        let primary_key = M::INFO.primary_key.ok_or(Error::MissingPrimaryKey)?;
        let statement = self
            .query()
            .filter(crate::Field::new(primary_key).eq(id))
            .build()?;
        Ok(self.fetch_all(&statement).await?.into_iter().next())
    }

    pub async fn first_where(&self, condition: crate::Condition) -> Result<Option<M>> {
        let statement = self.query().filter(condition).limit(1).build()?;
        Ok(self.fetch_all(&statement).await?.into_iter().next())
    }
}
