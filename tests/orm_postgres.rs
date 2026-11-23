#![cfg(all(feature = "postgres", feature = "derive"))]

use afastorm::{BindValue, Error, Field, Migration, Model, ModelRegistry, Orm};
#[cfg(feature = "migrate")]
use afastorm::{SchemaField, SchemaModel, SchemaSnapshot, Statement, migration};
use sqlx::FromRow;
use sqlx::postgres::types::PgRange;
use std::time::{SystemTime, UNIX_EPOCH};

static POSTGRES_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, FromRow, Model)]
#[orm(table = "afastorm_postgres_users")]
struct User {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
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
#[orm(
    table = "afastorm_postgres_json_documents",
    find_by(tenant_id, slug),
    find_json(payload.kind, eq, ne, string_match),
    find_json(payload.settings.rank, eq, numeric_compare),
    find_json(
        payload.settings,
        eq,
        contains,
        has_key,
        has_any_keys,
        has_all_keys
    ),
    find_json(payload.labels, eq, contains),
    find_json(payload.settings.null_value, eq)
)]
struct JsonDocument {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(find_by)]
    slug: String,
    tenant_id: i64,
    payload: serde_json::Value,
    optional_payload: Option<serde_json::Value>,
}

#[derive(Debug, Model)]
#[orm(table = "afastorm_postgres_arrays_ranges")]
struct ArrayRangeDocument {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    values: Vec<i32>,
    nullable_values: Vec<Option<i32>>,
    intervals: Vec<sqlx::postgres::types::PgInterval>,
    range: PgRange<i32>,
    optional_values: Option<Vec<String>>,
    optional_range: Option<PgRange<i32>>,
}

#[derive(Debug, Model)]
#[orm(table = "afastorm_typed_query_models")]
struct TypedQueryModel {
    #[orm(primary_key)]
    id: i64,
    #[orm(column = "display_name")]
    name: String,
    optional_name: Option<String>,
    rank: i32,
    active: bool,
}

#[derive(Debug, Model)]
#[orm(table = "afastorm_postgres_schema_defaults")]
struct SchemaDefaults {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(default_string = "member")]
    role: String,
    username: String,
    #[orm(column = "username_lower", generated_lowercase_of = "username")]
    username_lower: String,
}

async fn connect_test_database() -> Result<Orm<sqlx::Postgres>, Box<dyn std::error::Error>> {
    let url = std::env::var("AFASTORM_TEST_DATABASE_URL")?;
    Ok(Orm::<sqlx::Postgres>::connect(url).await?)
}

#[tokio::test]
#[ignore = "requires AFASTORM_TEST_DATABASE_URL pointing to a dedicated PostgreSQL test database"]
async fn postgres_schema_defaults_and_generated_columns_are_applied()
-> Result<(), Box<dyn std::error::Error>> {
    let _guard = POSTGRES_TEST_LOCK.lock().await;
    let orm = connect_test_database()
        .await?
        .with_models(ModelRegistry::new().register::<SchemaDefaults>());
    let repo = orm.repo::<SchemaDefaults>()?;
    repo.create_table().await?;
    orm.query("TRUNCATE TABLE afastorm_postgres_schema_defaults RESTART IDENTITY")
        .execute()
        .await?;

    let insert = orm
        .insert_into(SchemaDefaults::INFO.table_name)
        .value("username", "Ahrie".to_owned())
        .build()?;
    orm.execute(&insert).await?;

    let row: (String, String) = orm
        .query_as("SELECT role, username_lower FROM afastorm_postgres_schema_defaults")
        .fetch_one()
        .await?;
    assert_eq!(row, ("member".to_owned(), "ahrie".to_owned()));
    Ok(())
}

#[tokio::test]
async fn postgres_generated_fields_build_typed_conditions_and_ordering() -> Result<(), Error> {
    let orm = Orm::<sqlx::Postgres>::connect_lazy("postgres://localhost/afastorm")?
        .with_models(ModelRegistry::new().register::<TypedQueryModel>());
    let condition = TypedQueryModel::name
        .gte(String::from("Ada"))
        .and(TypedQueryModel::optional_name.is_null())
        .and(TypedQueryModel::rank.gt(2_i32))
        .and(TypedQueryModel::active.is_true());
    let statement = orm
        .repo::<TypedQueryModel>()?
        .query()
        .filter(condition)
        .order_by(TypedQueryModel::name.asc())
        .order_by(TypedQueryModel::rank.desc())
        .build()?;

    assert_eq!(
        statement.sql,
        "SELECT \"id\", \"display_name\", \"optional_name\", \"rank\", \"active\" FROM \"afastorm_typed_query_models\" WHERE (((\"display_name\" >= $1 AND \"optional_name\" IS NULL) AND \"rank\" > $2) AND \"active\" = $3) ORDER BY \"display_name\" ASC, \"rank\" DESC"
    );
    assert_eq!(statement.binds.len(), 3);
    Ok(())
}

#[tokio::test]
#[ignore = "requires AFASTORM_TEST_DATABASE_URL pointing to a dedicated PostgreSQL test database"]
async fn postgres_crud_soft_delete_and_version_lock() -> Result<(), Box<dyn std::error::Error>> {
    let _guard = POSTGRES_TEST_LOCK.lock().await;
    let orm = connect_test_database()
        .await?
        .with_models(ModelRegistry::new().register::<User>());
    let schema = orm.schema_snapshot()?;
    assert_eq!(schema.driver, "postgres");
    assert!(
        schema.models[0]
            .create_sql
            .contains("GENERATED BY DEFAULT AS IDENTITY")
    );

    let suffix = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let migration_version = format!("ci_{suffix}");
    let migration_table = format!("afastorm_pg_migration_probe_{suffix}");
    let up = format!("CREATE TABLE {migration_table} (id BIGINT PRIMARY KEY)");
    let down = format!("DROP TABLE {migration_table}");
    orm.migrate(&[Migration {
        version: &migration_version,
        name: "create migration probe",
        up: &[&up],
    }])
    .await?;
    assert!(
        orm.migration_status()
            .await?
            .iter()
            .any(|migration| migration.version == migration_version)
    );
    assert!(orm.rollback(&migration_version, &[&down]).await?);
    assert!(
        orm.migration_status()
            .await?
            .iter()
            .all(|migration| migration.version != migration_version)
    );

    let repo = orm.repo::<User>()?;
    repo.create_table().await?;
    let rollback_name = format!("rollback-{suffix}");
    let rollback_result = orm
        .transaction(async |transaction| {
            let mut user = User {
                id: None,
                name: rollback_name.clone(),
                created_at: String::new(),
                updated_at: String::new(),
                deleted_at: None,
                version: 0,
            };
            transaction.repo::<User>()?.insert(&mut user).await?;
            Err::<(), _>(Error::Query("force rollback".to_owned()))
        })
        .await;
    assert!(rollback_result.is_err());
    assert!(
        repo.first_where(Field::new("name").eq(rollback_name.clone()))
            .await?
            .is_none()
    );

    let user_name = format!("afastorm-test-{suffix}");
    let mut user = User {
        id: None,
        name: user_name,
        created_at: String::new(),
        updated_at: String::new(),
        deleted_at: None,
        version: 0,
    };
    repo.insert(&mut user).await?;
    let id = user.id.ok_or("PostgreSQL identity missing")?;
    let mut loaded = repo.find_by_id(id).await?.ok_or("row missing")?;
    assert!(!loaded.created_at.is_empty());
    assert!(!loaded.updated_at.is_empty());
    loaded.name = "Ada Lovelace".to_owned();
    repo.save(&mut loaded).await?;
    assert_eq!(loaded.version, 2);

    let mut stale = User {
        id: Some(id),
        name: "stale".to_owned(),
        created_at: String::new(),
        updated_at: String::new(),
        deleted_at: None,
        version: 1,
    };
    assert!(matches!(
        repo.update(&mut stale, None).await,
        Err(afastorm::Error::OptimisticLock)
    ));

    repo.delete_versioned(id, 1)
        .await
        .expect_err("stale deletion must be rejected");
    repo.delete_versioned(id, 2).await?;
    assert!(repo.find_by_id(id).await?.is_none());
    repo.restore_versioned(id, 2)
        .await
        .expect_err("stale restoration must be rejected");
    repo.restore_versioned(id, 3).await?;
    let restored = repo.find_by_id(id).await?.ok_or("restore failed")?;
    assert_eq!(restored.name, "Ada Lovelace");
    assert_eq!(restored.version, 4);
    repo.force_delete(id).await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires AFASTORM_TEST_DATABASE_URL pointing to a dedicated PostgreSQL test database"]
async fn postgres_transaction_commits_rolls_back_and_executes_scripts()
-> Result<(), Box<dyn std::error::Error>> {
    let _guard = POSTGRES_TEST_LOCK.lock().await;
    let orm = connect_test_database().await?;
    let suffix = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let table = format!("afastorm_pg_transaction_probe_{suffix}");
    orm.query(&format!("CREATE TABLE \"{table}\" (id BIGINT PRIMARY KEY)"))
        .execute()
        .await?;

    let script = format!(
        "INSERT INTO \"{table}\" (id) VALUES (1); INSERT INTO \"{table}\" (id) VALUES (2);"
    );
    let mut transaction = orm.begin().await?;
    assert_eq!(transaction.execute_script(&script).await?, 2);
    transaction.commit().await?;

    let mut transaction = orm.begin().await?;
    transaction
        .execute_script(&format!("INSERT INTO \"{table}\" (id) VALUES (3);"))
        .await?;
    transaction.rollback().await?;

    let count: (i64,) = orm
        .query_as(&format!("SELECT COUNT(*) FROM \"{table}\""))
        .fetch_one()
        .await?;
    assert_eq!(count.0, 2);
    orm.query(&format!("DROP TABLE \"{table}\""))
        .execute()
        .await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires AFASTORM_TEST_DATABASE_URL pointing to a dedicated PostgreSQL test database"]
async fn postgres_jsonb_values_round_trip_and_filter() -> Result<(), Box<dyn std::error::Error>> {
    use JsonDocumentFindBy as _;
    use JsonDocumentFindJson as _;

    let _guard = POSTGRES_TEST_LOCK.lock().await;
    let orm = connect_test_database()
        .await?
        .with_models(ModelRegistry::new().register::<JsonDocument>());
    let json_model = orm
        .schema_snapshot()?
        .models
        .into_iter()
        .find(|model| model.table_name == "afastorm_postgres_json_documents")
        .ok_or("JSONB model schema missing")?;
    assert!(
        json_model
            .fields
            .iter()
            .find(|field| field.column_name == "payload")
            .ok_or("JSONB field missing")?
            .definition
            .contains("JSONB")
    );
    let repo = orm.repo::<JsonDocument>()?;
    assert_eq!(
        repo.query()
            .select(afastorm::Field::new("payload"))
            .build()?
            .sql,
        "SELECT \"payload\" FROM \"afastorm_postgres_json_documents\""
    );
    orm.query("DROP TABLE IF EXISTS afastorm_postgres_json_documents")
        .execute()
        .await?;
    repo.create_table().await?;
    let json_columns: Vec<(String,)> = orm
        .query_as(
            "SELECT column_name FROM information_schema.columns \
             WHERE table_schema = current_schema() \
               AND table_name = 'afastorm_postgres_json_documents' \
               AND column_name IN ('payload', 'optional_payload') \
               AND data_type = 'jsonb' \
             ORDER BY column_name",
        )
        .fetch_all()
        .await?;
    assert_eq!(
        json_columns,
        vec![("optional_payload".to_owned(),), ("payload".to_owned(),)]
    );
    orm.query("TRUNCATE TABLE afastorm_postgres_json_documents RESTART IDENTITY")
        .execute()
        .await?;

    let payload = serde_json::json!({
        "kind": "post",
        "labels": ["rust", "orm"],
        "settings": { "published": true, "rank": 7, "null_value": null }
    });
    let mut document = JsonDocument {
        id: None,
        slug: "first-post".to_owned(),
        tenant_id: 23,
        payload: payload.clone(),
        optional_payload: Some(serde_json::json!({ "nested": [1, 2, 3] })),
    };
    repo.insert(&mut document).await?;
    let id = document.id.ok_or("PostgreSQL identity missing")?;

    let loaded = repo.find_by_id(id).await?.ok_or("JSONB row missing")?;
    assert_eq!(loaded.payload, payload);
    assert_eq!(
        loaded.optional_payload,
        Some(serde_json::json!({ "nested": [1, 2, 3] }))
    );
    assert!(
        repo.first_where(Field::new("payload").eq(payload.clone()))
            .await?
            .is_some()
    );
    assert_eq!(
        repo.find_by_slug("first-post".to_owned())
            .await?
            .ok_or("find_by field lookup failed")?
            .id,
        Some(id)
    );
    assert_eq!(
        repo.find_by_tenant_id_slug(23, "first-post".to_owned())
            .await?
            .ok_or("find_by composite lookup failed")?
            .id,
        Some(id)
    );
    assert!(
        repo.find_by_tenant_id_slug(99, "first-post".to_owned())
            .await?
            .is_none()
    );
    assert!(
        repo.find_json_eq_payload_kind(serde_json::json!("post"))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_ne_payload_kind(serde_json::json!("page"))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_ne_payload_kind(serde_json::json!("post"))
            .await?
            .is_none()
    );
    assert!(
        repo.find_json_starts_with_payload_kind("po".to_owned())
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_like_payload_kind("p%".to_owned())
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_string_contains_payload_kind("os".to_owned())
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_ends_with_payload_kind("ost".to_owned())
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_contains_payload_settings(serde_json::json!({"published": true}))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_eq_payload_settings(serde_json::json!({
            "published": true,
            "rank": 7,
            "null_value": null
        }))
        .await?
        .is_some()
    );
    assert!(
        repo.find_json_eq_payload_settings_rank(serde_json::json!(7))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_gt_payload_settings_rank(serde_json::Number::from(6))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_gte_payload_settings_rank(serde_json::Number::from(7))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_lt_payload_settings_rank(serde_json::Number::from(8))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_lte_payload_settings_rank(serde_json::Number::from(7))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_has_key_payload_settings("published".to_owned())
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_has_key_payload_settings("missing".to_owned())
            .await?
            .is_none()
    );
    assert!(
        repo.find_json_has_any_keys_payload_settings(vec![
            "missing".to_owned(),
            "published".to_owned()
        ])
        .await?
        .is_some()
    );
    assert!(
        repo.find_json_has_all_keys_payload_settings(vec![
            "published".to_owned(),
            "rank".to_owned(),
            "null_value".to_owned()
        ])
        .await?
        .is_some()
    );
    assert!(
        repo.find_json_eq_payload_labels(serde_json::json!(["rust", "orm"]))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_contains_payload_labels(serde_json::json!(["orm"]))
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_eq_payload_settings_null_value(serde_json::Value::Null)
            .await?
            .is_some()
    );
    assert!(
        repo.find_json_starts_with_payload_kind("po".to_owned())
            .await?
            .is_some()
    );
    let contained_id: (i64,) = orm
        .query_as("SELECT id FROM afastorm_postgres_json_documents WHERE payload @> ?")
        .bind(serde_json::json!({ "settings": { "published": true } }))
        .fetch_one()
        .await?;
    assert_eq!(contained_id.0, id);
    let json_operators: (bool, bool, bool) = orm
        .query_as(
            "SELECT payload ? 'kind', payload ?| array['labels'], payload ?& array['kind', 'settings'] \
             FROM afastorm_postgres_json_documents WHERE id = ?",
        )
        .bind(id)
        .fetch_one()
        .await?;
    assert_eq!(json_operators, (true, true, true));

    let mut updated = loaded;
    updated.payload["settings"]["rank"] = serde_json::json!(8);
    updated.optional_payload = None;
    repo.update(&mut updated, None).await?;
    let reloaded = repo
        .find_by_id(id)
        .await?
        .ok_or("updated JSONB row missing")?;
    assert_eq!(reloaded.payload["settings"]["rank"], 8);
    assert_eq!(reloaded.optional_payload, None);

    let raw: (String,) = orm
        .query_as("SELECT payload::text FROM afastorm_postgres_json_documents WHERE id = ?")
        .bind(id)
        .fetch_one()
        .await?;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&raw.0)?,
        reloaded.payload
    );
    repo.force_delete(id).await?;
    assert_eq!(
        repo.count().await?,
        0,
        "test row should be removed after generated lookup coverage"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires AFASTORM_TEST_DATABASE_URL pointing to a dedicated PostgreSQL test database"]
async fn postgres_arrays_and_ranges_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let _guard = POSTGRES_TEST_LOCK.lock().await;
    let orm = connect_test_database().await?;
    let direct_array = vec![2_i32, 4, 6];
    let decoded_array: (Vec<i32>,) = orm
        .query_as("SELECT ?")
        .bind(direct_array.clone())
        .fetch_one()
        .await?;
    assert_eq!(decoded_array.0, direct_array);
    let direct_range = PgRange::from(2_i32..8);
    let decoded_range: (PgRange<i32>,) = orm
        .query_as("SELECT ?")
        .bind(direct_range)
        .fetch_one()
        .await?;
    assert_eq!(decoded_range.0, direct_range);

    let orm = orm.with_models(ModelRegistry::new().register::<ArrayRangeDocument>());
    let repo = orm.repo::<ArrayRangeDocument>()?;
    repo.create_table().await?;

    let mut document = ArrayRangeDocument {
        id: None,
        values: vec![3, 5, 8],
        nullable_values: vec![Some(2), None, Some(4)],
        intervals: vec![sqlx::postgres::types::PgInterval {
            months: 1,
            days: 2,
            microseconds: 3_000_000,
        }],
        range: PgRange::from(10..20),
        optional_values: None,
        optional_range: None,
    };
    repo.insert(&mut document).await?;
    let loaded = repo
        .find_by_id(document.id.ok_or("array document ID missing")?)
        .await?
        .ok_or("array document missing")?;
    assert_eq!(loaded.values, document.values);
    assert_eq!(loaded.nullable_values, document.nullable_values);
    assert_eq!(loaded.intervals, document.intervals);
    assert_eq!(loaded.range.start, std::ops::Bound::Included(10));
    assert_eq!(loaded.range.end, std::ops::Bound::Excluded(20));
    assert_eq!(loaded.optional_values, None);
    assert_eq!(loaded.optional_range, None);

    let mut updated = loaded;
    updated.optional_values = Some(vec!["Ada".to_owned(), "quote: \" and slash: \\".to_owned()]);
    updated.optional_range = Some(PgRange::from(3_i32..9));
    repo.update(&mut updated, None).await?;
    let loaded = repo
        .find_by_id(updated.id.ok_or("array document ID missing")?)
        .await?
        .ok_or("updated array document missing")?;
    assert_eq!(loaded.optional_values, updated.optional_values);
    assert_eq!(loaded.optional_range, updated.optional_range);
    Ok(())
}

#[cfg(feature = "migrate")]
#[tokio::test]
#[ignore = "requires AFASTORM_TEST_DATABASE_URL pointing to a dedicated PostgreSQL test database"]
async fn postgres_generated_migrations_change_columns_transactionally()
-> Result<(), Box<dyn std::error::Error>> {
    let _guard = POSTGRES_TEST_LOCK.lock().await;
    let orm = connect_test_database().await?;
    let suffix = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let table = format!("afastorm_migration_{suffix}");
    let migrations_dir = std::env::temp_dir().join(format!(
        "afastorm-pg-migrations-{}-{suffix}",
        std::process::id()
    ));

    let make_schema = |fields: Vec<SchemaField>| {
        let columns = fields
            .iter()
            .map(|field| field.definition.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        SchemaSnapshot {
            format_version: 1,
            driver: "postgres".to_owned(),
            models: vec![SchemaModel {
                table_name: table.clone(),
                create_sql: format!("CREATE TABLE IF NOT EXISTS \"{table}\" ({columns})"),
                fields,
            }],
            indexes: Vec::new(),
        }
    };
    let field = |name: &str, definition: &str, nullable: bool| SchemaField {
        column_name: name.to_owned(),
        definition: definition.to_owned(),
        nullable,
        unique: false,
    };
    let initial = make_schema(vec![
        field("id", "\"id\" BIGINT PRIMARY KEY", false),
        field("code", "\"code\" TEXT", true),
        field("discarded", "\"discarded\" TEXT", true),
    ]);
    assert!(migration::create_schema_migration::<sqlx::Postgres>(
        &migrations_dir,
        "initial",
        &initial
    )?);
    assert_eq!(
        migration::apply_migrations(&orm, &migrations_dir)
            .await?
            .len(),
        1
    );
    let insert = Statement::<sqlx::Postgres>::from_sql(
        orm.dialect(),
        &format!("INSERT INTO \"{table}\" (id, code, discarded) VALUES (?, ?, ?)"),
        vec![
            BindValue::new(1_i64),
            BindValue::new("42".to_owned()),
            BindValue::new("discard this column".to_owned()),
        ],
    )?;
    orm.execute(&insert).await?;

    let updated = make_schema(vec![
        field("id", "\"id\" BIGINT PRIMARY KEY", false),
        field("code", "\"code\" BIGINT", true),
        field("added", "\"added\" TEXT", true),
    ]);
    assert!(migration::create_schema_migration::<sqlx::Postgres>(
        &migrations_dir,
        "change_columns",
        &updated
    )?);
    let paths = std::fs::read_dir(&migrations_dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    let up_path = paths
        .iter()
        .find(|path| path.to_string_lossy().ends_with("_change_columns.up.sql"))
        .ok_or("generated PostgreSQL up migration missing")?;
    let up_source = std::fs::read_to_string(up_path)?;
    assert_eq!(
        migration::split_sql(&up_source)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
        vec![
            format!(
                "ALTER TABLE \"{table}\" ALTER COLUMN \"code\" TYPE BIGINT USING \"code\"::BIGINT"
            ),
            format!("ALTER TABLE \"{table}\" DROP COLUMN \"discarded\""),
            format!("ALTER TABLE \"{table}\" ADD COLUMN \"added\" TEXT"),
        ]
    );
    assert_eq!(
        migration::apply_migrations(&orm, &migrations_dir)
            .await?
            .len(),
        1
    );
    let select_converted = Statement::<sqlx::Postgres>::from_sql(
        orm.dialect(),
        &format!("SELECT code FROM \"{table}\" WHERE id = ?"),
        vec![BindValue::new(1_i64)],
    )?;
    let converted: (i64,) = orm.fetch_one(&select_converted).await?;
    assert_eq!(converted.0, 42);

    let version = up_path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.split('_').next())
        .ok_or("migration version missing")?;
    let down_path = up_path.with_file_name(
        up_path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("migration filename missing")?
            .replace(".up.sql", ".down.sql"),
    );
    let down_source = std::fs::read_to_string(down_path)?;
    let down = migration::split_sql(&down_source)
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    assert_eq!(
        down,
        vec![
            format!("ALTER TABLE \"{table}\" DROP COLUMN \"added\""),
            format!("ALTER TABLE \"{table}\" ADD COLUMN \"discarded\" TEXT"),
            format!("ALTER TABLE \"{table}\" ALTER COLUMN \"code\" TYPE TEXT USING \"code\"::TEXT"),
        ]
    );
    let down_statements = down.iter().map(String::as_str).collect::<Vec<_>>();
    assert!(orm.rollback(version, &down_statements).await?);
    let select_rolled_back = Statement::<sqlx::Postgres>::from_sql(
        orm.dialect(),
        &format!("SELECT code, discarded FROM \"{table}\" WHERE id = ?"),
        vec![BindValue::new(1_i64)],
    )?;
    let rolled_back: (String, Option<String>) = orm.fetch_one(&select_rolled_back).await?;
    assert_eq!(rolled_back, ("42".to_owned(), None));

    let failed_table = format!("afastorm_ddl_rollback_{suffix}");
    std::fs::write(
        migrations_dir.join("zz_failed.up.sql"),
        format!("CREATE TABLE \"{failed_table}\" (id BIGINT); INVALID SQL;"),
    )?;
    assert!(
        migration::apply_migrations(&orm, &migrations_dir)
            .await
            .is_err()
    );
    let absent: (bool,) = orm
        .query_as("SELECT to_regclass(?) IS NULL")
        .bind(failed_table.clone())
        .fetch_one()
        .await?;
    assert!(absent.0, "DDL should roll back with the failed migration");

    let drop_table =
        Statement::from_sql(orm.dialect(), &format!("DROP TABLE \"{table}\""), vec![])?;
    orm.execute(&drop_table).await?;
    std::fs::remove_dir_all(migrations_dir)?;
    Ok(())
}
