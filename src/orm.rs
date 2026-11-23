use std::{marker::PhantomData, ops::AsyncFnOnce, sync::Arc};

use sqlx::{Arguments, AssertSqlSafe, FromRow, Pool, Transaction};

use crate::{
    BindValue, Dialect, Error, Model, ModelRegistry, OrmDatabase, QueryResult, Result, SchemaField,
    SchemaIndex, SchemaModel, SchemaSnapshot, Statement,
    query::{
        build_column_definition, build_create_table, delete_statement, delete_statement_with,
        insert_statement, update_statement,
    },
};

struct OrmInner<DB: OrmDatabase> {
    pool: Pool<DB>,
    dialect: DB::Dialect,
    registry: ModelRegistry,
}

impl<DB: OrmDatabase> Clone for OrmInner<DB> {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            dialect: DB::dialect(),
            registry: self.registry.clone(),
        }
    }
}

pub struct Orm<DB: OrmDatabase = crate::DefaultDatabase> {
    inner: Arc<OrmInner<DB>>,
}

impl<DB: OrmDatabase> Clone for Orm<DB> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<DB: OrmDatabase> Orm<DB>
where
    DB::SqlxArguments: Arguments<Database = DB> + sqlx::IntoArguments<DB>,
    for<'c> &'c mut DB::Connection: sqlx::Executor<'c, Database = DB>,
{
    pub fn connect_lazy(database_url: impl AsRef<str>) -> Result<Self> {
        let url = database_url.as_ref();
        let max_connections = if url.contains(":memory:") || url.contains("mode=memory") {
            1
        } else {
            10
        };
        let pool = sqlx::pool::PoolOptions::<DB>::new()
            .max_connections(max_connections)
            .connect_lazy(url)
            .map_err(|source| Error::Connect {
                driver: DB::NAME.to_owned(),
                source,
            })?;
        Ok(Self {
            inner: Arc::new(OrmInner {
                pool,
                dialect: DB::dialect(),
                registry: ModelRegistry::new(),
            }),
        })
    }

    pub async fn connect(database_url: impl AsRef<str>) -> Result<Self> {
        let url = database_url.as_ref();
        let max_connections = if url.contains(":memory:") || url.contains("mode=memory") {
            1
        } else {
            10
        };
        let pool = sqlx::pool::PoolOptions::<DB>::new()
            .max_connections(max_connections)
            .connect(url)
            .await
            .map_err(|source| Error::Connect {
                driver: DB::NAME.to_owned(),
                source,
            })?;
        Ok(Self {
            inner: Arc::new(OrmInner {
                pool,
                dialect: DB::dialect(),
                registry: ModelRegistry::new(),
            }),
        })
    }

    pub fn dialect(&self) -> &DB::Dialect {
        &self.inner.dialect
    }

    pub fn insert_into(&self, table: &str) -> crate::InsertBuilder<'_, DB>
    where
        DB::SqlxArguments: Arguments<Database = DB>,
    {
        crate::InsertBuilder::into(self.dialect(), table)
    }

    pub fn update(&self, table: &str) -> crate::UpdateBuilder<'_, DB>
    where
        DB::SqlxArguments: Arguments<Database = DB>,
    {
        crate::UpdateBuilder::table(self.dialect(), table)
    }

    pub fn delete_from(&self, table: &str) -> crate::DeleteBuilder<'_, DB>
    where
        DB::SqlxArguments: Arguments<Database = DB>,
    {
        crate::DeleteBuilder::from(self.dialect(), table)
    }

    pub fn select_from(&self, table: &str) -> crate::SelectBuilder<'_, DB>
    where
        DB::SqlxArguments: Arguments<Database = DB>,
    {
        crate::SelectBuilder::from(self.dialect(), table)
    }

    pub fn with_models(mut self, registry: ModelRegistry) -> Self {
        Arc::make_mut(&mut self.inner).registry = registry;
        self
    }

    pub fn registry(&self) -> &ModelRegistry {
        &self.inner.registry
    }

    pub fn model_metadata(&self) -> Vec<&'static crate::ModelInfo> {
        self.inner
            .registry
            .models()
            .iter()
            .map(|model| model.info)
            .collect()
    }

    pub fn schema_statements(&self) -> Result<Vec<Statement<DB>>> {
        let indexes = self.active_schema_indexes()?;
        let mut statements = self
            .inner
            .registry
            .models()
            .iter()
            .filter(|model| !model.info.ignore_migration)
            .map(|model| build_create_table(self.dialect(), model.info))
            .collect::<Result<Vec<_>>>()?;
        statements.extend(
            indexes
                .iter()
                .map(|index| crate::query::build_create_index(self.dialect(), index))
                .collect::<Result<Vec<_>>>()?,
        );
        Ok(statements)
    }

    pub fn schema_snapshot(&self) -> Result<SchemaSnapshot> {
        let registered_indexes = self.active_schema_indexes()?;
        let models = self
            .inner
            .registry
            .models()
            .iter()
            .filter(|registered| !registered.info.ignore_migration)
            .map(|registered| {
                let info = registered.info;
                let create_sql = build_create_table::<DB>(self.dialect(), info)?.sql;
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
        let indexes = registered_indexes
            .iter()
            .filter(|index| {
                self.inner.registry.models().iter().any(|model| {
                    !model.info.ignore_migration && model.info.table_name == index.table_name
                })
            })
            .map(|index| {
                let create_sql = crate::query::build_create_index::<DB>(self.dialect(), index)?.sql;
                let drop_sql = if self.dialect().name() == "mysql" {
                    format!(
                        "DROP INDEX {} ON {}",
                        self.dialect().quote_identifier(&index.name)?,
                        self.dialect().quote_identifier(&index.table_name)?
                    )
                } else {
                    format!(
                        "DROP INDEX IF EXISTS {}",
                        self.dialect().quote_identifier(&index.name)?
                    )
                };
                Ok(SchemaIndex {
                    name: index.name.clone(),
                    create_sql,
                    drop_sql,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(SchemaSnapshot {
            format_version: 1,
            driver: self.dialect().name().to_owned(),
            models,
            indexes,
        })
    }

    fn active_schema_indexes(&self) -> Result<Vec<crate::IndexDefinition>> {
        let mut indexes = Vec::new();
        let mut names = std::collections::HashSet::new();
        for index in self.inner.registry.indexes() {
            let model = self
                .inner
                .registry
                .models()
                .iter()
                .find(|model| model.info.table_name == index.table_name)
                .ok_or_else(|| {
                    Error::Query(format!(
                        "index `{}` references unregistered table `{}`",
                        index.name, index.table_name
                    ))
                })?;
            if model.info.ignore_migration {
                continue;
            }
            if !names.insert(&index.name) {
                return Err(Error::Query(format!(
                    "duplicate schema index name `{}`",
                    index.name
                )));
            }
            let contains_field = |column: &str| {
                model
                    .info
                    .fields
                    .iter()
                    .any(|field| field.column_name == column)
            };
            for column in &index.columns {
                if !contains_field(&column.name) {
                    return Err(Error::Query(format!(
                        "index `{}` references unknown column `{}.{}`",
                        index.name, index.table_name, column.name
                    )));
                }
            }
            for predicate in &index.predicates {
                let column = match predicate {
                    crate::IndexPredicate::IsNull(column)
                    | crate::IndexPredicate::IsNotNull(column)
                    | crate::IndexPredicate::IsTrue(column)
                    | crate::IndexPredicate::IsFalse(column) => column,
                };
                if !contains_field(column) {
                    return Err(Error::Query(format!(
                        "index `{}` predicate references unknown column `{}.{}`",
                        index.name, index.table_name, column
                    )));
                }
            }
            indexes.push(index.clone());
        }
        Ok(indexes)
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

    pub fn repo<M: Model<DB>>(&self) -> Result<Repository<M, DB>> {
        self.inner.registry.require::<M>()?;
        Ok(Repository {
            orm: self.clone(),
            _model: PhantomData,
        })
    }

    pub async fn begin(&self) -> Result<OrmTransaction<DB>> {
        Ok(OrmTransaction {
            transaction: Some(self.inner.pool.begin().await?),
            dialect: self.inner.dialect.clone(),
            registry: self.inner.registry.clone(),
        })
    }

    pub async fn transaction<F, T>(&self, callback: F) -> Result<T>
    where
        F: for<'a> AsyncFnOnce(&'a mut OrmTransaction<DB>) -> Result<T>,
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

    fn arguments(statement: &Statement<DB>) -> Result<DB::SqlxArguments> {
        let mut arguments = DB::SqlxArguments::default();
        for value in &statement.binds {
            value.add(&mut arguments)?;
        }
        Ok(arguments)
    }

    pub async fn execute(&self, statement: &Statement<DB>) -> Result<QueryResult> {
        let result = sqlx::query_with::<DB, _>(
            AssertSqlSafe(statement.sql.as_str()),
            Self::arguments(statement)?,
        )
        .execute(&self.inner.pool)
        .await?;
        Ok(QueryResult {
            rows_affected: DB::rows_affected(&result),
            last_insert_id: DB::last_insert_id(&result),
        })
    }

    pub async fn fetch_all<T>(&self, statement: &Statement<DB>) -> Result<Vec<T>>
    where
        for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
    {
        Ok(sqlx::query_as_with::<DB, T, _>(
            AssertSqlSafe(statement.sql.as_str()),
            Self::arguments(statement)?,
        )
        .fetch_all(&self.inner.pool)
        .await?)
    }

    pub async fn fetch_optional<T>(&self, statement: &Statement<DB>) -> Result<Option<T>>
    where
        for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
    {
        Ok(sqlx::query_as_with::<DB, T, _>(
            AssertSqlSafe(statement.sql.as_str()),
            Self::arguments(statement)?,
        )
        .fetch_optional(&self.inner.pool)
        .await?)
    }

    pub async fn fetch_one<T>(&self, statement: &Statement<DB>) -> Result<T>
    where
        for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
    {
        Ok(sqlx::query_as_with::<DB, T, _>(
            AssertSqlSafe(statement.sql.as_str()),
            Self::arguments(statement)?,
        )
        .fetch_one(&self.inner.pool)
        .await?)
    }

    pub async fn fetch_rows(&self, statement: &Statement<DB>) -> Result<Vec<DB::Row>> {
        Ok(sqlx::query_with::<DB, _>(
            AssertSqlSafe(statement.sql.as_str()),
            Self::arguments(statement)?,
        )
        .fetch_all(&self.inner.pool)
        .await?)
    }

    pub fn query(&self, sql: &str) -> SqlQuery<DB, DB::Row> {
        SqlQuery::new(self.clone(), sql)
    }

    pub fn query_as<T>(&self, sql: &str) -> SqlQuery<DB, T> {
        SqlQuery::new(self.clone(), sql)
    }

    pub async fn migrate(&self, migrations: &[crate::Migration<'_>]) -> Result<()> {
        let migration_table = if self.dialect().name() == "mysql" {
            "CREATE TABLE IF NOT EXISTS `_afastorm_migrations` (
                `version` VARCHAR(255) PRIMARY KEY,
                `name` TEXT NOT NULL,
                `applied_at` DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
            )"
        } else {
            "CREATE TABLE IF NOT EXISTS _afastorm_migrations (
                version TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            )"
        };
        self.execute(&Statement::from_sql(
            self.dialect(),
            migration_table,
            Vec::new(),
        )?)
        .await?;

        for migration in migrations {
            let select = Statement::from_sql(
                self.dialect(),
                "SELECT version FROM _afastorm_migrations WHERE version = ?",
                vec![DB::string_parameter(migration.version.to_owned())],
            )?;
            if !self.fetch_rows(&select).await?.is_empty() {
                continue;
            }
            let mut transaction = self.begin().await?;
            for sql in migration.up {
                transaction.execute_script(sql).await?;
            }
            let insert = Statement::from_sql(
                self.dialect(),
                "INSERT INTO _afastorm_migrations (version, name) VALUES (?, ?)",
                vec![
                    DB::string_parameter(migration.version.to_owned()),
                    DB::string_parameter(migration.name.to_owned()),
                ],
            )?;
            transaction.execute(&insert).await?;
            transaction.commit().await?;
        }
        Ok(())
    }

    #[cfg(feature = "migrate")]
    pub async fn migrate_schema(&self) -> Result<usize> {
        crate::migration::migrate_schema(self).await
    }

    pub async fn migration_status(&self) -> Result<Vec<AppliedMigration>> {
        let migration_table = if self.dialect().name() == "mysql" {
            "CREATE TABLE IF NOT EXISTS `_afastorm_migrations` (
                `version` VARCHAR(255) PRIMARY KEY,
                `name` TEXT NOT NULL,
                `applied_at` DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
            )"
        } else {
            "CREATE TABLE IF NOT EXISTS _afastorm_migrations (
                version TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            )"
        };
        self.execute(&Statement::from_sql(
            self.dialect(),
            migration_table,
            Vec::new(),
        )?)
        .await?;
        let status_sql = if self.dialect().name() == "mysql" {
            "SELECT `version`, `name`, CAST(`applied_at` AS CHAR) AS `applied_at` FROM `_afastorm_migrations` ORDER BY `version`"
        } else {
            "SELECT version, name, applied_at FROM _afastorm_migrations ORDER BY version"
        };
        let statement = Statement::from_sql(self.dialect(), status_sql, Vec::new())?;
        self.fetch_rows(&statement)
            .await?
            .iter()
            .map(|row| {
                Ok(AppliedMigration {
                    version: DB::decode_string(row, 0)?,
                    name: DB::decode_string(row, 1)?,
                    applied_at: DB::decode_string(row, 2)?,
                })
            })
            .collect()
    }

    pub async fn rollback(&self, version: &str, down: &[&str]) -> Result<bool> {
        let mut transaction = self.begin().await?;
        let select = Statement::from_sql(
            self.dialect(),
            "SELECT version FROM _afastorm_migrations WHERE version = ?",
            vec![DB::string_parameter(version.to_owned())],
        )?;
        if transaction.fetch_rows(&select).await?.is_empty() {
            transaction.rollback().await?;
            return Ok(false);
        }
        for sql in down {
            transaction.execute_script(sql).await?;
        }
        let delete = Statement::from_sql(
            self.dialect(),
            "DELETE FROM _afastorm_migrations WHERE version = ?",
            vec![DB::string_parameter(version.to_owned())],
        )?;
        transaction.execute(&delete).await?;
        transaction.commit().await?;
        Ok(true)
    }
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

fn restore_statement<DB: OrmDatabase>(
    dialect: &DB::Dialect,
    info: &crate::ModelInfo,
    id: BindValue<DB>,
    expected_version: Option<i64>,
) -> Result<Statement<DB>> {
    let soft_delete = info.soft_delete_field.ok_or_else(|| {
        Error::Query("restore requires a model with a soft-delete field".to_owned())
    })?;
    let primary_key = info.primary_key.ok_or(Error::MissingPrimaryKey)?;
    let table = dialect.quote_identifier(info.table_name)?;
    let soft_delete = dialect.quote_identifier(soft_delete)?;
    let primary_key = dialect.quote_identifier(primary_key)?;
    let mut assignments = vec![format!("{soft_delete} = NULL")];
    if let Some(version) = info.version_field {
        let version = dialect.quote_identifier(version)?;
        assignments.push(format!("{version} = {version} + 1"));
    }

    let mut binds = vec![id];
    let mut where_clause = format!("{primary_key} = {}", dialect.placeholder(1));
    if let (Some(version_column), Some(expected)) = (info.version_field, expected_version) {
        binds.push(DB::i64_parameter(expected));
        where_clause.push_str(&format!(
            " AND {} = {}",
            dialect.quote_identifier(version_column)?,
            dialect.placeholder(binds.len())
        ));
    }

    Ok(Statement {
        sql: format!(
            "UPDATE {table} SET {} WHERE {where_clause} AND {soft_delete} IS NOT NULL",
            assignments.join(", ")
        ),
        binds,
        marker: PhantomData,
    })
}

pub struct OrmTransaction<DB: OrmDatabase = crate::DefaultDatabase> {
    transaction: Option<Transaction<'static, DB>>,
    dialect: DB::Dialect,
    registry: ModelRegistry,
}

impl<DB: OrmDatabase> OrmTransaction<DB>
where
    DB::SqlxArguments: Arguments<Database = DB> + sqlx::IntoArguments<DB>,
    for<'c> &'c mut DB::Connection: sqlx::Executor<'c, Database = DB>,
{
    pub fn dialect(&self) -> &DB::Dialect {
        &self.dialect
    }

    pub fn insert_into(&self, table: &str) -> crate::InsertBuilder<'_, DB>
    where
        DB::SqlxArguments: Arguments<Database = DB>,
    {
        crate::InsertBuilder::into(self.dialect(), table)
    }

    pub fn update(&self, table: &str) -> crate::UpdateBuilder<'_, DB>
    where
        DB::SqlxArguments: Arguments<Database = DB>,
    {
        crate::UpdateBuilder::table(self.dialect(), table)
    }

    pub fn delete_from(&self, table: &str) -> crate::DeleteBuilder<'_, DB>
    where
        DB::SqlxArguments: Arguments<Database = DB>,
    {
        crate::DeleteBuilder::from(self.dialect(), table)
    }

    pub fn select_from(&self, table: &str) -> crate::SelectBuilder<'_, DB>
    where
        DB::SqlxArguments: Arguments<Database = DB>,
    {
        crate::SelectBuilder::from(self.dialect(), table)
    }

    pub fn query(&mut self, sql: &str) -> TransactionQuery<'_, DB, DB::Row> {
        TransactionQuery::new(self, sql)
    }

    pub fn query_as<T>(&mut self, sql: &str) -> TransactionQuery<'_, DB, T> {
        TransactionQuery::new(self, sql)
    }

    pub async fn execute_script(&mut self, sql: &str) -> Result<usize> {
        let statements = crate::sql_script::split_sql(sql);
        for statement in &statements {
            let statement =
                Statement::from_sql(self.dialect(), statement, Vec::<BindValue<DB>>::new())?;
            self.execute(&statement).await?;
        }
        Ok(statements.len())
    }

    #[cfg(feature = "migrate")]
    pub async fn drop_public_objects(&mut self) -> Result<usize> {
        if self.dialect().name() != "postgres" {
            return Err(Error::Query(
                "dropping all public objects is only supported by PostgreSQL".to_owned(),
            ));
        }
        self.execute_script(crate::migration::POSTGRES_DROP_PUBLIC_OBJECTS)
            .await
    }

    pub fn repo<M: Model<DB>>(&mut self) -> Result<TransactionRepository<'_, M, DB>> {
        self.registry.require::<M>()?;
        Ok(TransactionRepository {
            transaction: self,
            _model: PhantomData,
        })
    }

    fn arguments(statement: &Statement<DB>) -> Result<DB::SqlxArguments> {
        let mut arguments = DB::SqlxArguments::default();
        for value in &statement.binds {
            value.add(&mut arguments)?;
        }
        Ok(arguments)
    }

    fn transaction(&mut self) -> Result<&mut Transaction<'static, DB>> {
        self.transaction
            .as_mut()
            .ok_or_else(|| Error::Query("transaction is already completed".to_owned()))
    }

    pub async fn execute(&mut self, statement: &Statement<DB>) -> Result<QueryResult> {
        let result = sqlx::query_with::<DB, _>(
            AssertSqlSafe(statement.sql.as_str()),
            Self::arguments(statement)?,
        )
        .execute(&mut **self.transaction()?)
        .await?;
        Ok(QueryResult {
            rows_affected: DB::rows_affected(&result),
            last_insert_id: DB::last_insert_id(&result),
        })
    }

    pub async fn fetch_all<T>(&mut self, statement: &Statement<DB>) -> Result<Vec<T>>
    where
        for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
    {
        Ok(sqlx::query_as_with::<DB, T, _>(
            AssertSqlSafe(statement.sql.as_str()),
            Self::arguments(statement)?,
        )
        .fetch_all(&mut **self.transaction()?)
        .await?)
    }

    pub async fn fetch_optional<T>(&mut self, statement: &Statement<DB>) -> Result<Option<T>>
    where
        for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
    {
        Ok(sqlx::query_as_with::<DB, T, _>(
            AssertSqlSafe(statement.sql.as_str()),
            Self::arguments(statement)?,
        )
        .fetch_optional(&mut **self.transaction()?)
        .await?)
    }

    pub async fn fetch_one<T>(&mut self, statement: &Statement<DB>) -> Result<T>
    where
        for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
    {
        Ok(sqlx::query_as_with::<DB, T, _>(
            AssertSqlSafe(statement.sql.as_str()),
            Self::arguments(statement)?,
        )
        .fetch_one(&mut **self.transaction()?)
        .await?)
    }

    pub async fn fetch_rows(&mut self, statement: &Statement<DB>) -> Result<Vec<DB::Row>> {
        Ok(sqlx::query_with::<DB, _>(
            AssertSqlSafe(statement.sql.as_str()),
            Self::arguments(statement)?,
        )
        .fetch_all(&mut **self.transaction()?)
        .await?)
    }

    pub async fn commit(mut self) -> Result<()> {
        self.transaction
            .take()
            .ok_or_else(|| Error::Query("transaction is already completed".to_owned()))?
            .commit()
            .await?;
        Ok(())
    }

    pub async fn rollback(mut self) -> Result<()> {
        self.transaction
            .take()
            .ok_or_else(|| Error::Query("transaction is already completed".to_owned()))?
            .rollback()
            .await?;
        Ok(())
    }
}

pub struct TransactionQuery<'a, DB: OrmDatabase, T> {
    transaction: &'a mut OrmTransaction<DB>,
    sql: String,
    binds: Vec<BindValue<DB>>,
    _result: PhantomData<fn() -> T>,
}

impl<'a, DB: OrmDatabase, T> TransactionQuery<'a, DB, T>
where
    DB::SqlxArguments: Arguments<Database = DB> + sqlx::IntoArguments<DB>,
    for<'c> &'c mut DB::Connection: sqlx::Executor<'c, Database = DB>,
{
    fn new(transaction: &'a mut OrmTransaction<DB>, sql: &str) -> Self {
        Self {
            transaction,
            sql: sql.to_owned(),
            binds: Vec::new(),
            _result: PhantomData,
        }
    }

    pub fn bind<V>(mut self, value: V) -> Self
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        self.binds.push(BindValue::new(value));
        self
    }

    fn statement(&self) -> Result<Statement<DB>> {
        Statement::from_sql(self.transaction.dialect(), &self.sql, self.binds.clone())
    }

    pub async fn execute(self) -> Result<QueryResult> {
        let statement = self.statement()?;
        self.transaction.execute(&statement).await
    }
}

impl<DB, T> TransactionQuery<'_, DB, T>
where
    DB: OrmDatabase,
    DB::SqlxArguments: Arguments<Database = DB> + sqlx::IntoArguments<DB>,
    for<'c> &'c mut DB::Connection: sqlx::Executor<'c, Database = DB>,
    for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
{
    pub async fn fetch_one(self) -> Result<T> {
        let statement = self.statement()?;
        self.transaction.fetch_one(&statement).await
    }

    pub async fn fetch_optional(self) -> Result<Option<T>> {
        let statement = self.statement()?;
        self.transaction.fetch_optional(&statement).await
    }

    pub async fn fetch_all(self) -> Result<Vec<T>> {
        let statement = self.statement()?;
        self.transaction.fetch_all(&statement).await
    }
}

pub struct TransactionRepository<'a, M, DB: OrmDatabase = crate::DefaultDatabase> {
    transaction: &'a mut OrmTransaction<DB>,
    _model: PhantomData<fn() -> M>,
}

impl<M, DB> TransactionRepository<'_, M, DB>
where
    DB: OrmDatabase,
    DB::SqlxArguments: Arguments<Database = DB> + sqlx::IntoArguments<DB>,
    for<'c> &'c mut DB::Connection: sqlx::Executor<'c, Database = DB>,
    M: Model<DB>,
{
    pub fn insert_builder(&self) -> crate::InsertBuilder<'_, DB> {
        crate::InsertBuilder::into(self.transaction.dialect(), M::INFO.table_name)
    }

    pub fn update_builder(&self) -> crate::UpdateBuilder<'_, DB> {
        crate::UpdateBuilder::table(self.transaction.dialect(), M::INFO.table_name)
    }

    pub async fn insert(&mut self, model: &mut M) -> Result<u64> {
        model.initialize();
        let statement = insert_statement(
            self.transaction.dialect(),
            &M::INFO,
            &model.values(),
            model.primary_key_is_none(),
        )?;
        if model.generated_primary_key() {
            if self.transaction.dialect().name() == "mysql" {
                let result = self.transaction.execute(&statement).await?;
                if let Some(id) = result.last_insert_id {
                    model.set_generated_primary_key(id);
                }
                return Ok(result.rows_affected);
            }
            if let Some(row) = self.transaction.fetch_rows(&statement).await?.first() {
                model.set_generated_primary_key(DB::decode_i64(row, 0)?);
            }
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

    pub async fn delete<V>(&mut self, id: V) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let statement = delete_statement(
            self.transaction.dialect(),
            &M::INFO,
            BindValue::new(id),
            None,
        )?;
        Ok(self.transaction.execute(&statement).await?.rows_affected)
    }

    pub async fn delete_with<V, T>(&mut self, id: V, deleted_at: T) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
        T: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let statement = delete_statement_with(
            self.transaction.dialect(),
            &M::INFO,
            BindValue::new(id),
            Some(BindValue::new(deleted_at)),
            None,
        )?;
        Ok(self.transaction.execute(&statement).await?.rows_affected)
    }

    pub async fn delete_where(&mut self, condition: crate::Condition<DB>) -> Result<u64> {
        let dialect = self.transaction.dialect();
        let table = dialect.quote_identifier(M::INFO.table_name)?;
        let mut binds = Vec::new();
        let condition = condition.render(dialect, &mut binds)?;
        let statement = Statement {
            sql: format!("DELETE FROM {table} WHERE {condition}"),
            binds,
            marker: PhantomData,
        };
        Ok(self.transaction.execute(&statement).await?.rows_affected)
    }

    pub async fn soft_delete_where<T>(
        &mut self,
        condition: crate::Condition<DB>,
        deleted_at: T,
    ) -> Result<u64>
    where
        T: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let soft_delete = M::INFO.soft_delete_field.ok_or_else(|| {
            Error::Query("soft_delete_where requires a model with a soft-delete field".to_owned())
        })?;
        let dialect = self.transaction.dialect();
        let table = dialect.quote_identifier(M::INFO.table_name)?;
        let soft_delete = dialect.quote_identifier(soft_delete)?;
        let mut binds = vec![BindValue::new(deleted_at)];
        let condition = condition.render(dialect, &mut binds)?;
        let mut assignments = vec![format!(
            "{soft_delete} = {}",
            binds[0].placeholder(dialect, 1)
        )];
        if let Some(version) = M::INFO.version_field {
            let version = dialect.quote_identifier(version)?;
            assignments.push(format!("{version} = {version} + 1"));
        }
        let statement = Statement {
            sql: format!(
                "UPDATE {table} SET {} WHERE {condition} AND {soft_delete} IS NULL",
                assignments.join(", ")
            ),
            binds,
            marker: PhantomData,
        };
        Ok(self.transaction.execute(&statement).await?.rows_affected)
    }

    pub async fn delete_versioned<V>(&mut self, id: V, expected_version: i64) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let statement = delete_statement(
            self.transaction.dialect(),
            &M::INFO,
            BindValue::new(id),
            Some(expected_version),
        )?;
        let result = self.transaction.execute(&statement).await?;
        if result.rows_affected == 0 {
            return Err(Error::OptimisticLock);
        }
        Ok(result.rows_affected)
    }

    pub async fn force_delete<V>(&mut self, id: V) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let mut info = M::INFO;
        info.soft_delete_field = None;
        let statement =
            delete_statement(self.transaction.dialect(), &info, BindValue::new(id), None)?;
        Ok(self.transaction.execute(&statement).await?.rows_affected)
    }

    pub async fn restore<V>(&mut self, id: V) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        self.restore_inner(id, None).await
    }

    pub async fn restore_versioned<V>(&mut self, id: V, expected_version: i64) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        self.restore_inner(id, Some(expected_version)).await
    }

    async fn restore_inner<V>(&mut self, id: V, expected_version: Option<i64>) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let statement = restore_statement(
            self.transaction.dialect(),
            &M::INFO,
            BindValue::new(id),
            expected_version,
        )?;
        let result = self.transaction.execute(&statement).await?;
        if result.rows_affected == 0 && expected_version.is_some() {
            return Err(Error::OptimisticLock);
        }
        Ok(result.rows_affected)
    }

    pub fn query(&self) -> crate::SelectBuilder<'_, DB> {
        let mut query = crate::SelectBuilder::from(self.transaction.dialect(), M::INFO.table_name)
            .with_model_fields(M::INFO.fields);
        if let Some(soft_delete) = M::INFO.soft_delete_field {
            query = query.filter(crate::Field::new(soft_delete).is_null());
        }
        query
    }

    pub async fn execute(&mut self, statement: &Statement<DB>) -> Result<QueryResult> {
        self.transaction.execute(statement).await
    }

    pub async fn fetch_all_as<T>(&mut self, statement: &Statement<DB>) -> Result<Vec<T>>
    where
        for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
    {
        self.transaction.fetch_all(statement).await
    }

    pub async fn fetch_optional_as<T>(&mut self, statement: &Statement<DB>) -> Result<Option<T>>
    where
        for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
    {
        self.transaction.fetch_optional(statement).await
    }

    pub async fn fetch_one_as<T>(&mut self, statement: &Statement<DB>) -> Result<T>
    where
        for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
    {
        self.transaction.fetch_one(statement).await
    }

    pub async fn count(&mut self) -> Result<i64> {
        self.count_inner(None).await
    }

    pub async fn count_where(&mut self, condition: crate::Condition<DB>) -> Result<i64> {
        self.count_inner(Some(condition)).await
    }

    async fn count_inner(&mut self, condition: Option<crate::Condition<DB>>) -> Result<i64> {
        let dialect = self.transaction.dialect();
        let table = dialect.quote_identifier(M::INFO.table_name)?;
        let mut statement = Statement::<DB> {
            sql: format!("SELECT COUNT(*) FROM {table}"),
            binds: Vec::new(),
            marker: PhantomData,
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
        let rows = self.transaction.fetch_rows(&statement).await?;
        let row = rows
            .first()
            .ok_or_else(|| Error::Query("COUNT query returned no row".to_owned()))?;
        Ok(DB::decode_i64(row, 0)?)
    }

    pub async fn fetch_all(&mut self, statement: &Statement<DB>) -> Result<Vec<M>> {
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

    pub async fn find_by_id<V>(&mut self, id: V) -> Result<Option<M>>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let primary_key = M::INFO.primary_key.ok_or(Error::MissingPrimaryKey)?;
        let statement = self
            .query()
            .filter(crate::Field::new(primary_key).eq(id))
            .limit(1)
            .build()?;
        Ok(self.fetch_all(&statement).await?.into_iter().next())
    }

    pub async fn first_where(&mut self, condition: crate::Condition<DB>) -> Result<Option<M>> {
        let statement = self.query().filter(condition).limit(1).build()?;
        Ok(self.fetch_all(&statement).await?.into_iter().next())
    }
}

pub struct Repository<M, DB: OrmDatabase = crate::DefaultDatabase> {
    orm: Orm<DB>,
    _model: PhantomData<fn() -> M>,
}

impl<M, DB> Repository<M, DB>
where
    DB: OrmDatabase,
    DB::SqlxArguments: Arguments<Database = DB> + sqlx::IntoArguments<DB>,
    for<'c> &'c mut DB::Connection: sqlx::Executor<'c, Database = DB>,
    M: Model<DB>,
{
    pub fn insert_builder(&self) -> crate::InsertBuilder<'_, DB> {
        crate::InsertBuilder::into(self.orm.dialect(), M::INFO.table_name)
    }

    pub fn update_builder(&self) -> crate::UpdateBuilder<'_, DB> {
        crate::UpdateBuilder::table(self.orm.dialect(), M::INFO.table_name)
    }

    pub async fn execute(&self, statement: &Statement<DB>) -> Result<QueryResult> {
        self.orm.execute(statement).await
    }

    pub async fn create_table(&self) -> Result<()> {
        self.orm
            .execute(&crate::query::build_create_table::<DB>(
                self.orm.dialect(),
                &M::INFO,
            )?)
            .await?;
        Ok(())
    }

    pub async fn insert(&self, model: &mut M) -> Result<u64> {
        let mut transaction = self.orm.begin().await?;
        let result = transaction.repo::<M>()?.insert(model).await?;
        transaction.commit().await?;
        Ok(result)
    }

    pub async fn save(&self, model: &mut M) -> Result<u64> {
        let mut transaction = self.orm.begin().await?;
        let result = transaction.repo::<M>()?.save(model).await?;
        transaction.commit().await?;
        Ok(result)
    }

    pub async fn update(&self, model: &mut M, expected_version: Option<i64>) -> Result<u64> {
        let mut transaction = self.orm.begin().await?;
        let result = transaction
            .repo::<M>()?
            .update(model, expected_version)
            .await?;
        transaction.commit().await?;
        Ok(result)
    }

    pub async fn delete_where(&self, condition: crate::Condition<DB>) -> Result<u64> {
        let mut transaction = self.orm.begin().await?;
        let result = transaction.repo::<M>()?.delete_where(condition).await?;
        transaction.commit().await?;
        Ok(result)
    }

    pub async fn soft_delete_where<T>(
        &self,
        condition: crate::Condition<DB>,
        deleted_at: T,
    ) -> Result<u64>
    where
        T: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let mut transaction = self.orm.begin().await?;
        let result = transaction
            .repo::<M>()?
            .soft_delete_where(condition, deleted_at)
            .await?;
        transaction.commit().await?;
        Ok(result)
    }

    pub async fn delete<V>(&self, id: V) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let mut transaction = self.orm.begin().await?;
        let result = transaction.repo::<M>()?.delete(id).await?;
        transaction.commit().await?;
        Ok(result)
    }

    pub async fn delete_with<V, T>(&self, id: V, deleted_at: T) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
        T: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let mut transaction = self.orm.begin().await?;
        let result = transaction.repo::<M>()?.delete_with(id, deleted_at).await?;
        transaction.commit().await?;
        Ok(result)
    }

    pub async fn delete_versioned<V>(&self, id: V, expected_version: i64) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let mut transaction = self.orm.begin().await?;
        let result = transaction
            .repo::<M>()?
            .delete_versioned(id, expected_version)
            .await?;
        transaction.commit().await?;
        Ok(result)
    }

    pub async fn force_delete<V>(&self, id: V) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let mut transaction = self.orm.begin().await?;
        let result = transaction.repo::<M>()?.force_delete(id).await?;
        transaction.commit().await?;
        Ok(result)
    }

    pub async fn restore<V>(&self, id: V) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let mut transaction = self.orm.begin().await?;
        let result = transaction.repo::<M>()?.restore(id).await?;
        transaction.commit().await?;
        Ok(result)
    }

    pub async fn restore_versioned<V>(&self, id: V, expected_version: i64) -> Result<u64>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let mut transaction = self.orm.begin().await?;
        let result = transaction
            .repo::<M>()?
            .restore_versioned(id, expected_version)
            .await?;
        transaction.commit().await?;
        Ok(result)
    }

    pub fn query(&self) -> crate::SelectBuilder<'_, DB> {
        let mut query = crate::SelectBuilder::from(self.orm.dialect(), M::INFO.table_name)
            .with_model_fields(M::INFO.fields);
        if let Some(soft_delete) = M::INFO.soft_delete_field {
            query = query.filter(crate::Field::new(soft_delete).is_null());
        }
        query
    }

    pub async fn all(&self) -> Result<Vec<M>> {
        let statement = self.query().build()?;
        self.fetch_models(&statement).await
    }

    pub async fn fetch_all(&self, statement: &Statement<DB>) -> Result<Vec<M>> {
        self.fetch_models(statement).await
    }

    pub async fn fetch_all_as<T>(&self, statement: &Statement<DB>) -> Result<Vec<T>>
    where
        for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
    {
        self.orm.fetch_all(statement).await
    }

    pub async fn fetch_optional<T>(&self, statement: &Statement<DB>) -> Result<Option<T>>
    where
        for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
    {
        self.orm.fetch_optional(statement).await
    }

    pub async fn fetch_one<T>(&self, statement: &Statement<DB>) -> Result<T>
    where
        for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
    {
        self.orm.fetch_one(statement).await
    }

    pub async fn find_by_id<V>(&self, id: V) -> Result<Option<M>>
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        let primary_key = M::INFO.primary_key.ok_or(Error::MissingPrimaryKey)?;
        let statement = self
            .query()
            .filter(crate::Field::new(primary_key).eq(id))
            .limit(1)
            .build()?;
        Ok(self.fetch_models(&statement).await?.into_iter().next())
    }

    pub async fn first_where(&self, condition: crate::Condition<DB>) -> Result<Option<M>> {
        let statement = self.query().filter(condition).limit(1).build()?;
        Ok(self.fetch_models(&statement).await?.into_iter().next())
    }

    async fn fetch_models(&self, statement: &Statement<DB>) -> Result<Vec<M>> {
        self.orm
            .fetch_rows(statement)
            .await?
            .iter()
            .map(M::from_orm_row)
            .collect()
    }

    pub async fn count(&self) -> Result<i64> {
        self.count_inner(None).await
    }

    pub async fn count_where(&self, condition: crate::Condition<DB>) -> Result<i64> {
        self.count_inner(Some(condition)).await
    }

    async fn count_inner(&self, condition: Option<crate::Condition<DB>>) -> Result<i64> {
        let dialect = self.orm.dialect();
        let table = dialect.quote_identifier(M::INFO.table_name)?;
        let mut statement = Statement::<DB> {
            sql: format!("SELECT COUNT(*) FROM {table}"),
            binds: Vec::new(),
            marker: PhantomData,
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
        let rows = self.orm.fetch_rows(&statement).await?;
        let row = rows
            .first()
            .ok_or_else(|| Error::Query("COUNT query returned no row".to_owned()))?;
        Ok(DB::decode_i64(row, 0)?)
    }
}

pub struct SqlQuery<DB: OrmDatabase, T> {
    orm: Orm<DB>,
    sql: String,
    binds: Vec<BindValue<DB>>,
    _result: PhantomData<fn() -> T>,
}

impl<DB: OrmDatabase, T> SqlQuery<DB, T>
where
    DB::SqlxArguments: Arguments<Database = DB> + sqlx::IntoArguments<DB>,
    for<'c> &'c mut DB::Connection: sqlx::Executor<'c, Database = DB>,
{
    fn new(orm: Orm<DB>, sql: &str) -> Self {
        Self {
            orm,
            sql: sql.to_owned(),
            binds: Vec::new(),
            _result: PhantomData,
        }
    }

    pub fn bind<V>(mut self, value: V) -> Self
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        self.binds.push(BindValue::new(value));
        self
    }

    fn statement(&self) -> Result<Statement<DB>> {
        Statement::from_sql(self.orm.dialect(), &self.sql, self.binds.clone())
    }

    pub async fn execute(self) -> Result<QueryResult> {
        self.orm.execute(&self.statement()?).await
    }
}

impl<DB, T> SqlQuery<DB, T>
where
    DB: OrmDatabase,
    DB::SqlxArguments: Arguments<Database = DB> + sqlx::IntoArguments<DB>,
    for<'c> &'c mut DB::Connection: sqlx::Executor<'c, Database = DB>,
    for<'r> T: FromRow<'r, DB::Row> + Send + Unpin,
{
    pub async fn fetch_one(self) -> Result<T> {
        self.orm.fetch_one(&self.statement()?).await
    }

    pub async fn fetch_optional(self) -> Result<Option<T>> {
        self.orm.fetch_optional(&self.statement()?).await
    }

    pub async fn fetch_all(self) -> Result<Vec<T>> {
        self.orm.fetch_all(&self.statement()?).await
    }
}
