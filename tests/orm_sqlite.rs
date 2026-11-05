#![cfg(all(feature = "sqlite", feature = "derive"))]

use afastorm::{
    Dialect, Error, Field, FieldType, Migration, Model, ModelRegistry, Orm, Result, Statement,
    Value,
};
use sqlx::FromRow;

#[derive(Debug, FromRow, Model)]
#[orm(
    table = "orm_users",
    admin(label = "用户", list, detail, create, update, delete)
)]
struct User {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(unique, admin(label = "名称", list, detail, create, update))]
    name: String,
    #[orm(soft_delete)]
    deleted_at: Option<String>,
    #[orm(version)]
    version: i64,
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
        repo: &Repository<FindByUser>,
        email: String,
    ) -> Result<Option<FindByUser>> {
        repo.find_by_email(email).await
    }
}

mod generated_find_json_trait_scope {
    use super::{FindJsonDocument, FindJsonDocumentFindJson};
    use afastorm::{Repository, Result};

    pub async fn by_theme(
        repo: &Repository<FindJsonDocument>,
        theme: serde_json::Value,
    ) -> Result<Option<FindJsonDocument>> {
        repo.find_json_eq_profile_settings_theme(theme).await
    }
}

fn registry() -> ModelRegistry {
    ModelRegistry::new().register::<User>()
}

#[derive(Clone, Copy)]
struct CustomSqliteDialect;

impl Dialect for CustomSqliteDialect {
    fn name(&self) -> &'static str {
        "sqlite"
    }

    fn quote_identifier(&self, identifier: &str) -> Result<String> {
        afastorm::SqliteDialect.quote_identifier(identifier)
    }

    fn placeholder(&self, index: usize) -> String {
        afastorm::SqliteDialect.placeholder(index)
    }

    fn column_type(&self, field_type: FieldType) -> &'static str {
        afastorm::SqliteDialect.column_type(field_type)
    }

    fn auto_increment_primary_key(&self) -> &'static str {
        afastorm::SqliteDialect.auto_increment_primary_key()
    }

    fn boolean_default(&self, value: bool) -> &'static str {
        afastorm::SqliteDialect.boolean_default(value)
    }
}

#[tokio::test]
async fn custom_dialect_can_use_a_sqlx_any_driver() -> Result<(), Error> {
    let orm = Orm::connect_with_dialect("sqlite::memory:", CustomSqliteDialect, 1).await?;
    assert_eq!(orm.driver(), afastorm::OrmDriver::Custom);
    let value: (i64,) = orm.query_as("SELECT ?").bind(7_i64).fetch_one().await?;
    assert_eq!(value.0, 7);
    assert!(
        Orm::connect_with_dialect("sqlite::memory:", CustomSqliteDialect, 0)
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn transaction_commits_and_rolls_back_without_pool_arguments()
-> Result<(), Box<dyn std::error::Error>> {
    let orm = Orm::connect("sqlite::memory:").await?;
    orm.query("CREATE TABLE transaction_probe (id INTEGER PRIMARY KEY)")
        .execute()
        .await?;

    let mut transaction = orm.begin().await?;
    let insert = Statement::from_sql(
        orm.dialect(),
        "INSERT INTO transaction_probe (id) VALUES (?)",
        vec![Value::I64(1)],
    )?;
    transaction.execute(&insert).await?;
    transaction.rollback().await?;
    let count: (i64,) = orm
        .query_as("SELECT COUNT(*) FROM transaction_probe")
        .fetch_one()
        .await?;
    assert_eq!(count.0, 0);

    let mut transaction = orm.begin().await?;
    let insert = Statement::from_sql(
        orm.dialect(),
        "INSERT INTO transaction_probe (id) VALUES (?)",
        vec![Value::I64(2)],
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
async fn transaction_supports_model_repository_operations() -> Result<(), Box<dyn std::error::Error>>
{
    let orm = Orm::connect("sqlite::memory:")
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
    let orm = Orm::connect("sqlite::memory:")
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
    let orm = Orm::connect("sqlite::memory:")
        .await?
        .with_models(registry());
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
    assert_eq!(
        serde_json::from_str::<afastorm::SchemaSnapshot>(&serde_json::to_string(&snapshot)?)?,
        snapshot
    );
    Ok(())
}

#[tokio::test]
async fn inferred_table_names_and_automatic_fields_match_their_types()
-> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(HTTPServer::INFO.table_name, "http_server");
    let orm = Orm::connect("sqlite::memory:")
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
    let orm = Orm::connect("sqlite::memory:")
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
    assert_eq!(
        statement.binds,
        vec![
            Value::String("Ada".to_owned()),
            Value::I32(2),
            Value::Bool(true)
        ]
    );
    Ok(())
}

#[tokio::test]
async fn generated_find_by_methods_query_single_and_multiple_fields()
-> Result<(), Box<dyn std::error::Error>> {
    let orm = Orm::connect("sqlite::memory:")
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

    let orm = Orm::connect("sqlite::memory:")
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
    let orm = Orm::connect("sqlite::memory:")
        .await?
        .with_models(registry());
    const {
        assert!(User::INFO.admin_enabled);
        assert!(User::INFO.admin_delete);
    }
    let name = User::INFO
        .fields
        .iter()
        .find(|field| field.column_name == "name")
        .expect("name metadata");
    assert_eq!(name.admin_label, Some("名称"));
    assert!(name.admin_list && name.admin_detail && name.admin_create && name.admin_update);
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
    let orm = Orm::connect("sqlite::memory:")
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
    let orm = Orm::connect("sqlite::memory:")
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
        repo.query().select("payload").build()?.sql,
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
