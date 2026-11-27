#![cfg(all(feature = "sqlite", feature = "derive"))]

use afastorm::{
    BindValue, Error, Field, FieldType, Migration, Model, ModelRegistry, Orm, Result, Statement,
};
use sqlx::FromRow;

#[derive(Debug, FromRow, Model)]
#[orm(table = "orm_users")]
struct User {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(unique)]
    name: String,
    #[orm(soft_delete)]
    deleted_at: Option<String>,
    #[orm(version)]
    version: i64,
}

#[derive(Debug, FromRow, Model)]
#[orm(table = "orm_schema_defaults")]
struct SchemaDefaults {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[cfg(feature = "uuid")]
    #[orm(default_uuid)]
    tid: sqlx::types::Uuid,
    #[orm(default_string = "member")]
    role: String,
    username: String,
    #[orm(column = "username_lower", generated_lowercase_of = "username")]
    username_lower: String,
}

#[derive(Debug, FromRow, Model)]
#[orm(table = "orm_json_documents")]
struct JsonDocument {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    payload: serde_json::Value,
    optional_payload: Option<serde_json::Value>,
}

#[derive(Debug, FromRow, Model)]
#[orm(table = "ignored_migration_models", ignore_migration)]
struct IgnoredMigrationModel {
    #[orm(primary_key)]
    id: i64,
}

#[derive(Debug, FromRow, Model)]
struct HTTPServer {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(auto_create)]
    created_text: String,
    #[orm(auto_update)]
    updated_seconds: i64,
    #[orm(auto_update)]
    updated_fraction: f64,
    #[orm(auto_create)]
    created_json: serde_json::Value,
    #[orm(auto_update)]
    active: bool,
    #[orm(soft_delete)]
    deleted_at: Option<i64>,
    #[orm(version)]
    version: i32,
}

#[derive(Debug, FromRow, Model)]
#[orm(table = "typed_query_models")]
struct TypedQueryModel {
    #[orm(primary_key)]
    id: i64,
    #[orm(column = "display_name")]
    name: String,
    optional_name: Option<String>,
    rank: i32,
    active: bool,
}

#[derive(Debug, FromRow, Model)]
#[orm(
    table = "schema_index_models",
    index(owner_id, slug),
    unique,
    index(owner_id, external_ref)
)]
struct SchemaIndexModel {
    #[orm(primary_key)]
    id: i64,
    #[orm(column = "owner_key")]
    owner_id: String,
    slug: String,
    #[orm(index)]
    email: String,
    #[orm(unique)]
    external_ref: String,
}

#[derive(Debug, FromRow, Model)]
#[orm(table = "find_by_users", find_by(name, tenant_id))]
struct FindByUser {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(find_by)]
    email: String,
    name: String,
    tenant_id: i64,
}

#[derive(Debug, FromRow, Model)]
#[orm(
    table = "find_json_documents",
    find_json(profile.settings.theme, eq, ne, string_match),
    find_json(profile.settings.age, numeric_compare),
    find_json(profile.settings, eq, contains, has_key, has_any_keys, has_all_keys),
    find_json(profile.permissions, contains),
    find_json(profile.null_value, eq),
    find_json(optional_profile.details, eq)
)]
struct FindJsonDocument {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    profile: serde_json::Value,
    optional_profile: Option<serde_json::Value>,
}

mod generated_find_by_trait_scope {
    use super::{FindByUser, FindByUserFindBy};
    use afastorm::{Repository, Result};

    pub async fn by_email(
        repo: &Repository<FindByUser, sqlx::Sqlite>,
        email: String,
    ) -> Result<Option<FindByUser>> {
        repo.find_by_email(email).await
    }
}

mod generated_find_json_trait_scope {
    use super::{FindJsonDocument, FindJsonDocumentFindJson};
    use afastorm::{Repository, Result};

    pub async fn by_theme(
        repo: &Repository<FindJsonDocument, sqlx::Sqlite>,
        theme: serde_json::Value,
    ) -> Result<Option<FindJsonDocument>> {
        repo.find_json_eq_profile_settings_theme(theme).await
    }
}

fn registry() -> ModelRegistry {
    ModelRegistry::new().register::<User>()
}

#[cfg(feature = "migrate")]
#[tokio::test]
async fn dropping_all_public_objects_rejects_non_postgres_dialects() -> Result<(), Error> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:").await?;
    let mut transaction = orm.begin().await?;
    let error = transaction.drop_public_objects().await.unwrap_err();
    assert!(error.to_string().contains("only supported by PostgreSQL"));
    transaction.rollback().await?;
    Ok(())
}

#[cfg(feature = "migrate")]
#[tokio::test]
async fn schema_registry_migrations_create_initial_schema_and_apply_changes() -> Result<(), Error> {
    let registry = ModelRegistry::new().register::<User>();
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(registry);

    assert_eq!(orm.migrate_schema().await?, 1);
    assert_eq!(orm.migrate_schema().await?, 0);

    let expanded = orm.clone().with_models(
        ModelRegistry::new()
            .register::<User>()
            .register::<SchemaDefaults>(),
    );
    assert_eq!(expanded.migrate_schema().await?, 1);
    assert_eq!(expanded.migrate_schema().await?, 0);
    Ok(())
}

#[tokio::test]
async fn sqlite_orm_uses_the_compile_time_database_type() -> Result<(), Error> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:").await?;
    let value: (i64,) = orm.query_as("SELECT ?").bind(7_i64).fetch_one().await?;
    assert_eq!(value.0, 7);
    Ok(())
}

#[tokio::test]
async fn ignored_models_are_excluded_from_schema_migrations() -> Result<(), Error> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(ModelRegistry::new().register::<IgnoredMigrationModel>());

    assert!(orm.schema_statements()?.is_empty());
    assert!(orm.schema_snapshot()?.models.is_empty());
    orm.create_registered_tables().await?;

    let table_count: (i64,) = orm
        .query_as("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?")
        .bind("ignored_migration_models")
        .fetch_one()
        .await?;
    assert_eq!(table_count.0, 0);

    Ok(())
}

#[tokio::test]
async fn transaction_commits_and_rolls_back_without_pool_arguments()
-> Result<(), Box<dyn std::error::Error>> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:").await?;
    orm.query("CREATE TABLE transaction_probe (id INTEGER PRIMARY KEY)")
        .execute()
        .await?;

    let mut transaction = orm.begin().await?;
    let insert = Statement::<sqlx::Sqlite>::from_sql(
        orm.dialect(),
        "INSERT INTO transaction_probe (id) VALUES (?)",
        vec![BindValue::new(1_i64)],
    )?;
    transaction.execute(&insert).await?;
    transaction.rollback().await?;
    let count: (i64,) = orm
        .query_as("SELECT COUNT(*) FROM transaction_probe")
        .fetch_one()
        .await?;
    assert_eq!(count.0, 0);

    let mut transaction = orm.begin().await?;
    let insert = Statement::<sqlx::Sqlite>::from_sql(
        orm.dialect(),
        "INSERT INTO transaction_probe (id) VALUES (?)",
        vec![BindValue::new(2_i64)],
    )?;
    transaction.execute(&insert).await?;
    transaction.commit().await?;
    let count: (i64,) = orm
        .query_as("SELECT COUNT(*) FROM transaction_probe")
        .fetch_one()
        .await?;
    assert_eq!(count.0, 1);
    Ok(())
}

#[tokio::test]
async fn transaction_queries_and_scripts_use_the_orm() -> Result<(), Error> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:").await?;
    let mut transaction = orm.begin().await?;
    let count = transaction
        .execute_script(
            "CREATE TABLE transaction_script_probe (id INTEGER PRIMARY KEY); \
             INSERT INTO transaction_script_probe (id) VALUES (1);",
        )
        .await?;
    assert_eq!(count, 2);

    let row: (i64,) = transaction
        .query_as("SELECT COUNT(*) FROM transaction_script_probe WHERE id = ?")
        .bind(1_i64)
        .fetch_one()
        .await?;
    assert_eq!(row.0, 1);
    let missing: Option<(i64,)> = transaction
        .query_as("SELECT id FROM transaction_script_probe WHERE id = ?")
        .bind(2_i64)
        .fetch_optional()
        .await?;
    assert!(missing.is_none());
    transaction.rollback().await?;

    Ok(())
}

#[tokio::test]
async fn transaction_supports_model_repository_operations() -> Result<(), Box<dyn std::error::Error>>
{
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(registry());
    let users = orm.repo::<User>()?;
    users.create_table().await?;

    let mut transaction = orm.begin().await?;
    let mut user = User {
        id: None,
        name: "before".to_owned(),
        deleted_at: None,
        version: 0,
    };
    transaction.repo::<User>()?.insert(&mut user).await?;
    let user_id = user.id.expect("generated user id");

    let mut loaded = transaction
        .repo::<User>()?
        .find_by_id(user_id)
        .await?
        .expect("inserted user is visible in transaction");
    loaded.name = "after".to_owned();
    transaction
        .repo::<User>()?
        .update(&mut loaded, None)
        .await?;
    assert_eq!(loaded.version, 2);
    assert_eq!(
        transaction.repo::<User>()?.count().await?,
        1,
        "updated user remains visible"
    );

    transaction.repo::<User>()?.delete(user_id).await?;
    assert_eq!(transaction.repo::<User>()?.count().await?, 0);
    transaction.repo::<User>()?.restore(user_id).await?;
    transaction.commit().await?;

    let saved = users
        .find_by_id(user_id)
        .await?
        .expect("committed user is visible");
    assert_eq!(saved.name, "after");
    assert_eq!(saved.version, 4);
    assert!(saved.deleted_at.is_none());
    Ok(())
}

#[tokio::test]
async fn transaction_callback_commits_on_success_and_rolls_back_on_error()
-> Result<(), Box<dyn std::error::Error>> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(registry());
    orm.repo::<User>()?.create_table().await?;

    let created_id = orm
        .transaction(async |transaction| {
            let mut user = User {
                id: None,
                name: "committed".to_owned(),
                deleted_at: None,
                version: 0,
            };
            transaction.repo::<User>()?.insert(&mut user).await?;
            Ok(user.id.expect("generated user id"))
        })
        .await?;
    assert!(orm.repo::<User>()?.find_by_id(created_id).await?.is_some());

    let error = orm
        .transaction(async |transaction| {
            let mut user = User {
                id: None,
                name: "rolled back".to_owned(),
                deleted_at: None,
                version: 0,
            };
            transaction.repo::<User>()?.insert(&mut user).await?;
            Err::<(), _>(Error::Query("force rollback".to_owned()))
        })
        .await
        .expect_err("callback error is returned");
    assert!(error.to_string().contains("force rollback"));
    assert_eq!(orm.repo::<User>()?.count().await?, 1);
    Ok(())
}

#[tokio::test]
async fn exports_registered_schema_and_creates_model_tables()
-> Result<(), Box<dyn std::error::Error>> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(
            registry().index(
                afastorm::IndexDefinition::new("ux_live_user_name", "orm_users")
                    .column("name")
                    .unique()
                    .where_null("deleted_at"),
            ),
        );
    orm.create_registered_tables().await?;
    let snapshot = orm.schema_snapshot()?;
    assert_eq!(snapshot.driver, "sqlite");
    let user_table = snapshot
        .models
        .iter()
        .find(|model| model.table_name == "orm_users")
        .expect("registered model schema");
    assert!(user_table.create_sql.contains("CREATE TABLE IF NOT EXISTS"));
    assert!(
        user_table
            .fields
            .iter()
            .any(|field| field.definition == "\"id\" INTEGER PRIMARY KEY AUTOINCREMENT")
    );
    let automatic_orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(ModelRegistry::new().register::<HTTPServer>());
    let automatic_snapshot = automatic_orm.schema_snapshot()?;
    let automatic_table = automatic_snapshot
        .models
        .iter()
        .find(|model| model.table_name == "http_server")
        .expect("registered model with automatic timestamp fields");
    assert!(
        automatic_table
            .fields
            .iter()
            .any(|field| field.column_name == "created_text"
                && field.definition.contains("DEFAULT (CURRENT_TIMESTAMP)"))
    );
    assert_eq!(snapshot.indexes.len(), 1);
    assert!(
        snapshot.indexes[0]
            .create_sql
            .contains("WHERE \"deleted_at\" IS NULL")
    );
    assert_eq!(
        serde_json::from_str::<afastorm::SchemaSnapshot>(&serde_json::to_string(&snapshot)?)?,
        snapshot
    );
    Ok(())
}

#[tokio::test]
async fn derives_model_and_field_indexes_from_orm_attributes()
-> Result<(), Box<dyn std::error::Error>> {
    let orm = Orm::<sqlx::Sqlite>::connect_lazy("sqlite::memory:")?
        .with_models(ModelRegistry::new().register::<SchemaIndexModel>());
    let snapshot = orm.schema_snapshot()?;

    assert_eq!(snapshot.indexes.len(), 3);
    assert_eq!(
        snapshot.indexes[0].name,
        "uq_schema_index_models_owner_key_slug"
    );
    assert!(
        snapshot.indexes[0]
            .create_sql
            .contains("CREATE UNIQUE INDEX")
    );
    assert!(
        snapshot.indexes[0]
            .create_sql
            .contains("\"owner_key\", \"slug\"")
    );
    assert_eq!(
        snapshot.indexes[1].name,
        "idx_schema_index_models_owner_key_external_ref"
    );
    assert!(snapshot.indexes[1].create_sql.contains("CREATE INDEX"));
    assert!(
        snapshot.indexes[1]
            .create_sql
            .contains("\"owner_key\", \"external_ref\"")
    );
    assert_eq!(snapshot.indexes[2].name, "idx_schema_index_models_email");
    assert!(snapshot.indexes[2].create_sql.contains("CREATE INDEX"));
    assert!(
        snapshot.models[0]
            .fields
            .iter()
            .any(|field| field.column_name == "external_ref" && field.unique)
    );
    Ok(())
}

#[tokio::test]
async fn schema_defaults_and_generated_columns_are_applied()
-> Result<(), Box<dyn std::error::Error>> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(ModelRegistry::new().register::<SchemaDefaults>());
    let snapshot = orm.schema_snapshot()?;
    let schema = &snapshot.models[0];
    #[cfg(feature = "uuid")]
    assert!(
        schema
            .fields
            .iter()
            .any(|field| field.column_name == "tid" && field.definition.contains("DEFAULT"))
    );
    assert!(
        schema
            .fields
            .iter()
            .any(|field| field.column_name == "role"
                && field.definition.contains("DEFAULT 'member'"))
    );
    assert!(schema.fields.iter().any(|field| {
        field.column_name == "username_lower"
            && field
                .definition
                .contains("GENERATED ALWAYS AS (lower(\"username\")) STORED")
    }));
    orm.create_registered_tables().await?;
    let insert = orm
        .insert_into("orm_schema_defaults")
        .value("username", "Ahrie")
        .build()?;
    orm.execute(&insert).await?;
    let select = orm
        .select_from("orm_schema_defaults")
        .select(SchemaDefaults::role.untyped())
        .select(SchemaDefaults::username_lower.untyped())
        .build()?;
    let row: (String, String) = orm.fetch_one(&select).await?;
    assert_eq!(row, ("member".to_owned(), "ahrie".to_owned()));
    Ok(())
}

#[tokio::test]
async fn inferred_table_names_and_automatic_fields_match_their_types()
-> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(HTTPServer::INFO.table_name, "http_server");
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(ModelRegistry::new().register::<HTTPServer>());
    let repo = orm.repo::<HTTPServer>()?;
    repo.create_table().await?;

    let mut server = HTTPServer {
        id: None,
        created_text: String::new(),
        updated_seconds: 0,
        updated_fraction: 0.0,
        created_json: serde_json::Value::Null,
        active: false,
        deleted_at: None,
        version: 99,
    };
    repo.insert(&mut server).await?;
    assert_eq!(server.version, 1);
    let id = server.id.expect("generated server id");
    let mut created = repo.find_by_id(id).await?.expect("created server");
    assert!(!created.created_text.is_empty());
    assert!(created.updated_seconds > 0);
    assert!(created.updated_fraction > 0.0);
    assert_eq!(
        created.created_json,
        serde_json::Value::String(created.created_text.clone())
    );
    assert!(created.active);

    let created_text = created.created_text.clone();
    let prior_fraction = created.updated_fraction;
    created.created_text = "must not overwrite auto_create".to_owned();
    std::thread::sleep(std::time::Duration::from_millis(10));
    repo.update(&mut created, None).await?;
    let updated = repo.find_by_id(id).await?.expect("updated server");
    assert_eq!(updated.created_text, created_text);
    assert!(updated.updated_fraction > prior_fraction);
    assert_eq!(updated.version, 2);

    repo.delete_versioned(id, 2).await?;
    let deleted: (Option<i64>,) = orm
        .query_as("SELECT deleted_at FROM http_server WHERE id = ?")
        .bind(id)
        .fetch_one()
        .await?;
    assert!(deleted.0.is_some_and(|timestamp| timestamp > 0));
    repo.restore_versioned(id, 3).await?;
    let restored = repo.find_by_id(id).await?.expect("restored server");
    assert_eq!(restored.version, 4);
    assert_eq!(restored.deleted_at, None);
    Ok(())
}

#[tokio::test]
async fn generated_model_fields_build_typed_conditions_and_ordering() -> Result<(), Error> {
    let condition = TypedQueryModel::name
        .gte(String::from("Ada"))
        .and(TypedQueryModel::optional_name.is_null())
        .and(TypedQueryModel::rank.gt(2_i32))
        .and(TypedQueryModel::active.is_true());
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(ModelRegistry::new().register::<TypedQueryModel>());
    let statement = orm
        .repo::<TypedQueryModel>()?
        .query()
        .filter(condition)
        .order_by(TypedQueryModel::name.asc())
        .order_by(TypedQueryModel::rank.desc())
        .build()?;
    assert_eq!(
        statement.sql,
        "SELECT \"id\", \"display_name\", \"optional_name\", \"rank\", \"active\" FROM \"typed_query_models\" WHERE (((\"display_name\" >= ? AND \"optional_name\" IS NULL) AND \"rank\" > ?) AND \"active\" = ?) ORDER BY \"display_name\" ASC, \"rank\" DESC"
    );
    assert_eq!(statement.binds.len(), 3);
    Ok(())
}

#[tokio::test]
async fn generated_find_by_methods_query_single_and_multiple_fields()
-> Result<(), Box<dyn std::error::Error>> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(ModelRegistry::new().register::<FindByUser>());
    let repo = orm.repo::<FindByUser>()?;
    repo.create_table().await?;

    let mut user = FindByUser {
        id: None,
        email: "ada@example.com".to_owned(),
        name: "Ada".to_owned(),
        tenant_id: 42,
    };
    repo.insert(&mut user).await?;

    let by_email = generated_find_by_trait_scope::by_email(&repo, "ada@example.com".to_owned())
        .await?
        .expect("generated field lookup");
    assert_eq!(by_email.id, user.id);

    let by_name_and_tenant = repo
        .find_by_name_tenant_id("Ada".to_owned(), 42)
        .await?
        .expect("generated composite lookup");
    assert_eq!(by_name_and_tenant.id, user.id);
    assert!(
        repo.find_by_name_tenant_id("Ada".to_owned(), 7)
            .await?
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn generated_find_json_methods_cover_json_lookup_operations()
-> Result<(), Box<dyn std::error::Error>> {
    use serde_json::{Value as JsonValue, json};

    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(ModelRegistry::new().register::<FindJsonDocument>());
    let repo = orm.repo::<FindJsonDocument>()?;
    repo.create_table().await?;
    let expected_profile = json!({
        "settings": {
            "theme": "dark",
            "age": 32,
            "name": "Ada",
            "nested": { "enabled": true }
        },
        "permissions": ["read", "write"],
        "null_value": null
    });
    let mut document = FindJsonDocument {
        id: None,
        profile: expected_profile.clone(),
        optional_profile: None,
    };
    repo.insert(&mut document).await?;
    orm.query("UPDATE find_json_documents SET profile = ? WHERE id = ?")
        .bind(
            r#"{"settings":{"name":"Ada","age":32,"theme":"dark","nested":{"enabled":true}},"permissions":["read","write"],"null_value":null}"#,
        )
        .bind(document.id.expect("generated JSON document id"))
        .execute()
        .await?;

    let found = generated_find_json_trait_scope::by_theme(&repo, json!("dark"))
        .await?
        .expect("exact JSON path lookup");
    assert_eq!(found.id, document.id);
    assert!(
        repo.find_json_eq_profile_settings(json!({
            "nested": { "enabled": true },
            "theme": "dark",
            "name": "Ada",
            "age": 32
        }))
        .await?
        .is_some()
    );
    assert!(
        repo.find_json_ne_profile_settings_theme(json!("light"))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_gt_profile_settings_age(serde_json::Number::from(31))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_gte_profile_settings_age(serde_json::Number::from(32))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_lt_profile_settings_age(serde_json::Number::from(33))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_lte_profile_settings_age(serde_json::Number::from(32))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_like_profile_settings_theme("d%".to_owned())
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_starts_with_profile_settings_theme("da".to_owned())
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_starts_with_profile_settings_theme("DA".to_owned())
            .await?
            .is_none()
    );
    assert!(
        repo.find_json_starts_with_profile_settings_theme("da%".to_owned())
            .await?
            .is_none()
    );
    assert!(
        repo.find_json_ends_with_profile_settings_theme("rk".to_owned())
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_string_contains_profile_settings_theme("ar".to_owned())
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_contains_profile_settings(json!({
            "theme": "dark",
            "nested": { "enabled": true }
        }))
        .await?
        .is_some()
    );
    assert!(
        repo.find_json_has_key_profile_settings("age".to_owned())
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_has_any_keys_profile_settings(vec![
            "missing".to_owned(),
            "theme".to_owned()
        ])
        .await?
        .is_some()
    );
    assert!(
        repo.find_json_has_all_keys_profile_settings(vec!["theme".to_owned(), "age".to_owned()])
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_contains_profile_permissions(json!(["write"]))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_eq_profile_null_value(JsonValue::Null)
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_eq_optional_profile_details(JsonValue::Null)
            .await?
            .is_none()
    );
    assert!(
        repo.find_json_ne_profile_settings_theme(json!("dark"))
            .await?
            .is_none()
    );
    assert!(expected_profile.is_object());
    Ok(())
}

#[tokio::test]
async fn sqlite_model_crud_migrations_soft_delete_and_version_lock()
-> Result<(), Box<dyn std::error::Error>> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(registry());
    let repo = orm.repo::<User>()?;

    orm.migrate(&[Migration {
        version: "0001",
        name: "create users",
        up: &["CREATE TABLE orm_users (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE,
                deleted_at TEXT NULL,
                version INTEGER NOT NULL
            )"],
    }])
    .await?;
    assert_eq!(orm.migration_status().await?.len(), 1);
    orm.migrate(&[Migration {
        version: "0002",
        name: "create migration probe",
        up: &["CREATE TABLE migration_probe (id INTEGER PRIMARY KEY)"],
    }])
    .await?;
    assert_eq!(orm.migration_status().await?.len(), 2);
    assert!(
        orm.rollback("0002", &["DROP TABLE migration_probe"])
            .await?
    );
    assert_eq!(orm.migration_status().await?.len(), 1);
    orm.migrate(&[Migration {
        version: "0001",
        name: "create users",
        up: &["SELECT 1"],
    }])
    .await?;

    let mut user = User {
        id: None,
        name: "Ada".to_owned(),
        deleted_at: None,
        version: 0,
    };
    assert_eq!(repo.insert(&mut user).await?, 1);
    let id = user.id.expect("generated primary key");
    assert_eq!(user.version, 1);

    let mut loaded = repo.find_by_id(id).await?.expect("inserted record");
    assert_eq!(loaded.version, 1);
    loaded.name = "Ada Lovelace".to_owned();
    assert_eq!(repo.save(&mut loaded).await?, 1);
    assert_eq!(loaded.version, 2);

    let mut stale = User {
        id: Some(id),
        name: "Stale update".to_owned(),
        deleted_at: None,
        version: 1,
    };
    assert!(matches!(
        repo.update(&mut stale, None).await,
        Err(afastorm::Error::OptimisticLock)
    ));

    assert!(matches!(
        repo.delete_versioned(id, 1).await,
        Err(afastorm::Error::OptimisticLock)
    ));
    assert_eq!(repo.delete_versioned(id, 2).await?, 1);
    assert!(repo.find_by_id(id).await?.is_none());
    assert!(repo.all().await?.is_empty());
    assert!(matches!(
        repo.restore_versioned(id, 2).await,
        Err(afastorm::Error::OptimisticLock)
    ));
    assert_eq!(repo.restore_versioned(id, 3).await?, 1);
    let restored = repo.find_by_id(id).await?.expect("restored record");
    assert_eq!(restored.name, "Ada Lovelace");
    assert_eq!(restored.version, 4);
    assert_eq!(repo.force_delete(id).await?, 1);
    assert!(repo.find_by_id(id).await?.is_none());
    Ok(())
}

#[tokio::test]
async fn sqlite_queries_bind_values_and_preserve_question_marks_in_strings() {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await
        .expect("in-memory SQLite connection");
    let value: (String,) = orm
        .query_as("SELECT '?' || ?")
        .bind("safe")
        .fetch_one()
        .await
        .expect("query");
    assert_eq!(value.0, "?safe");
}

#[tokio::test]
async fn sqlite_json_values_round_trip_and_filter() -> Result<(), Box<dyn std::error::Error>> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(ModelRegistry::new().register::<JsonDocument>());
    orm.create_registered_tables().await?;
    assert_eq!(JsonDocument::INFO.fields[1].field_type, FieldType::Json);
    assert!(
        orm.schema_snapshot()?
            .models
            .iter()
            .find(|model| model.table_name == "orm_json_documents")
            .unwrap()
            .fields[1]
            .definition
            .contains("TEXT")
    );
    let repo = orm.repo::<JsonDocument>()?;
    assert_eq!(
        repo.query()
            .select(afastorm::Field::new("payload"))
            .build()?
            .sql,
        "SELECT \"payload\" FROM \"orm_json_documents\""
    );
    let payload = serde_json::json!({
        "name": "Ada",
        "roles": ["author", "admin"],
        "settings": { "enabled": true, "threshold": 3 }
    });
    let mut document = JsonDocument {
        id: None,
        payload: payload.clone(),
        optional_payload: Some(serde_json::json!([1, 2, null])),
    };
    repo.insert(&mut document).await?;
    let id = document.id.expect("generated JSON document id");

    let loaded = repo.find_by_id(id).await?.expect("inserted JSON document");
    assert_eq!(loaded.payload, payload);
    assert_eq!(
        loaded.optional_payload,
        Some(serde_json::json!([1, 2, null]))
    );
    assert!(
        repo.first_where(Field::new("payload").eq(payload.clone()))
            .await?
            .is_some()
    );

    let mut updated = loaded;
    updated.optional_payload = None;
    repo.update(&mut updated, None).await?;
    let loaded = repo.find_by_id(id).await?.expect("updated JSON document");
    assert_eq!(loaded.optional_payload, None);

    let raw: (String,) = orm
        .query_as("SELECT ?")
        .bind(payload.clone())
        .fetch_one()
        .await?;
    assert_eq!(serde_json::from_str::<serde_json::Value>(&raw.0)?, payload);
    Ok(())
}
