#![cfg(all(feature = "mysql", feature = "derive"))]

use afastorm::{Error, Migration, Model, ModelRegistry, Orm};
use sqlx::FromRow;
use std::time::{SystemTime, UNIX_EPOCH};

static MYSQL_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, FromRow, Model)]
#[orm(table = "afastorm_mysql_users", find_by(name))]
struct User {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(unique)]
    name: String,
    #[orm(auto_create)]
    created_at: String,
    #[orm(auto_update)]
    updated_at: String,
    #[orm(soft_delete)]
    deleted_at: Option<i64>,
    #[orm(version)]
    version: i64,
}

#[derive(Debug, FromRow, Model)]
#[orm(table = "afastorm_mysql_json_documents", find_by(slug))]
struct JsonDocument {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    slug: String,
    payload: serde_json::Value,
    optional_payload: Option<serde_json::Value>,
}

fn database_url() -> Result<String, Error> {
    std::env::var("AFASTORM_MYSQL_TEST_DATABASE_URL")
        .map_err(|error| Error::Config(error.to_string()))
}

async fn connect_test_database() -> Result<Orm<sqlx::MySql>, Box<dyn std::error::Error>> {
    Ok(Orm::<sqlx::MySql>::connect(database_url()?).await?)
}

#[tokio::test]
#[ignore = "requires AFASTORM_MYSQL_TEST_DATABASE_URL pointing to a dedicated MySQL test database"]
async fn mysql_crud_soft_delete_and_version_lock() -> Result<(), Box<dyn std::error::Error>> {
    let _guard = MYSQL_TEST_LOCK.lock().await;
    let orm = connect_test_database()
        .await?
        .with_models(ModelRegistry::new().register::<User>());
    let repo = orm.repo::<User>()?;
    repo.create_table().await?;
    orm.query("TRUNCATE TABLE `afastorm_mysql_users`")
        .execute()
        .await?;

    let mut user = User {
        id: None,
        name: "Ada Lovelace".to_owned(),
        created_at: String::new(),
        updated_at: String::new(),
        deleted_at: None,
        version: 0,
    };
    repo.insert(&mut user).await?;
    assert_eq!(user.version, 1);
    let id = user.id.ok_or("MySQL identity missing")?;

    let duplicate = User {
        id: None,
        name: "Ada Lovelace".to_owned(),
        created_at: String::new(),
        updated_at: String::new(),
        deleted_at: None,
        version: 0,
    };
    let mut duplicate = duplicate;
    assert!(repo.insert(&mut duplicate).await.is_err());

    let loaded = repo.find_by_id(id).await?.ok_or("row missing")?;
    assert_eq!(loaded.name, "Ada Lovelace");
    assert!(!loaded.created_at.is_empty());

    let mut stale = loaded;
    stale.name = "Stale".to_owned();
    stale.version = 1;
    let saved = repo.save(&mut stale).await?;
    assert_eq!(saved, 1);
    assert_eq!(stale.version, 2);

    repo.delete_versioned(id, 1)
        .await
        .expect_err("stale deletion must be rejected");
    repo.delete_versioned(id, 2).await?;
    assert!(repo.find_by_id(id).await?.is_none());
    repo.restore_versioned(id, 2)
        .await
        .expect_err("stale restoration must be rejected");
    repo.restore_versioned(id, 3).await?;
    assert!(repo.find_by_id(id).await?.is_some());
    repo.force_delete(id).await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires AFASTORM_MYSQL_TEST_DATABASE_URL pointing to a dedicated MySQL test database"]
async fn mysql_transactions_migrations_and_scripts() -> Result<(), Box<dyn std::error::Error>> {
    let _guard = MYSQL_TEST_LOCK.lock().await;
    let orm = connect_test_database().await?;
    let suffix = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let table = format!("afastorm_mysql_transaction_probe_{suffix}");
    orm.query(&format!("CREATE TABLE `{table}` (`id` BIGINT PRIMARY KEY)"))
        .execute()
        .await?;

    let mut transaction = orm.begin().await?;
    transaction
        .execute_script(&format!(
            "INSERT INTO `{table}` (`id`) VALUES (1); INSERT INTO `{table}` (`id`) VALUES (2);"
        ))
        .await?;
    transaction.commit().await?;

    let mut transaction = orm.begin().await?;
    transaction
        .execute_script(&format!("INSERT INTO `{table}` (`id`) VALUES (3);"))
        .await?;
    transaction.rollback().await?;

    let count: (i64,) = orm
        .query_as(&format!("SELECT COUNT(*) FROM `{table}`"))
        .fetch_one()
        .await?;
    assert_eq!(count.0, 2);

    let migration_version = format!("mysql_ci_{suffix}");
    orm.migrate(&[Migration {
        version: &migration_version,
        name: "create migration probe",
        up: &[&format!(
            "CREATE TABLE `afastorm_mysql_migration_{suffix}` (`id` BIGINT PRIMARY KEY)"
        )],
    }])
    .await?;
    assert!(
        orm.migration_status()
            .await?
            .iter()
            .any(|migration| migration.version == migration_version)
    );

    orm.query(&format!("DROP TABLE `{table}`"))
        .execute()
        .await?;
    orm.query(&format!("DROP TABLE `afastorm_mysql_migration_{suffix}`"))
        .execute()
        .await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires AFASTORM_MYSQL_TEST_DATABASE_URL pointing to a dedicated MySQL test database"]
async fn mysql_json_values_and_generated_find_by() -> Result<(), Box<dyn std::error::Error>> {
    use JsonDocumentFindBy as _;

    let _guard = MYSQL_TEST_LOCK.lock().await;
    let orm = connect_test_database()
        .await?
        .with_models(ModelRegistry::new().register::<JsonDocument>());
    let repo = orm.repo::<JsonDocument>()?;
    orm.query("DROP TABLE IF EXISTS `afastorm_mysql_json_documents`")
        .execute()
        .await?;
    repo.create_table().await?;
    let json_columns: Vec<(String,)> = orm
        .query_as(
            "SELECT COLUMN_NAME FROM information_schema.columns \
             WHERE TABLE_SCHEMA = DATABASE() \
               AND TABLE_NAME = 'afastorm_mysql_json_documents' \
               AND COLUMN_NAME IN ('payload', 'optional_payload') \
               AND LOWER(DATA_TYPE) = 'json' \
             ORDER BY COLUMN_NAME",
        )
        .fetch_all()
        .await?;
    assert_eq!(
        json_columns,
        vec![("optional_payload".to_owned(),), ("payload".to_owned(),)]
    );
    orm.query("TRUNCATE TABLE `afastorm_mysql_json_documents`")
        .execute()
        .await?;

    let payload = serde_json::json!({
        "name": "Ada",
        "roles": ["author", "admin"],
        "settings": {"enabled": true}
    });
    let mut document = JsonDocument {
        id: None,
        slug: "ada".to_owned(),
        payload: payload.clone(),
        optional_payload: Some(serde_json::json!({"nested": [1, 2]})),
    };
    repo.insert(&mut document).await?;
    let loaded = repo
        .find_by_slug("ada".to_owned())
        .await?
        .ok_or("generated MySQL find_by lookup failed")?;
    assert_eq!(loaded.payload, payload);
    assert_eq!(
        loaded.optional_payload,
        Some(serde_json::json!({"nested": [1, 2]}))
    );
    Ok(())
}
