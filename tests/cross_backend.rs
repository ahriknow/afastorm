#![cfg(feature = "derive")]

use afastorm::{Error, Migration, Model, ModelRegistry, Orm, OrmDatabase, Result, SortDirection};
use sqlx::{Arguments, Encode, Executor, FromRow, Type};
#[cfg(feature = "uuid")]
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(feature = "uuid")]
static NEXT_UUID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Default)]
struct LocalCache {
    value: String,
}

#[derive(Debug, Clone, PartialEq, FromRow, Model)]
#[orm(table = "afastorm_cross_backend")]
struct CrossBackendCompatibility {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    name: String,
    code: i32,
    small_code: i16,
    large_code: i64,
    ratio: f64,
    score: f32,
    active: bool,
    data: Vec<u8>,
    payload: serde_json::Value,
    optional_name: Option<String>,
    optional_payload: Option<serde_json::Value>,
    #[sqlx(skip)]
    #[orm(ignore)]
    local_cache: LocalCache,
    #[cfg(feature = "uuid")]
    #[orm(unique)]
    uuid: uuid::Uuid,
    #[cfg(feature = "chrono")]
    date: chrono::NaiveDate,
    #[cfg(feature = "chrono")]
    time: chrono::NaiveTime,
    #[cfg(feature = "chrono")]
    timestamp: chrono::NaiveDateTime,
    #[cfg(feature = "time")]
    time_date: time::Date,
    #[cfg(feature = "time")]
    time_clock: time::Time,
    #[cfg(feature = "time")]
    time_datetime: time::PrimitiveDateTime,
    #[cfg(feature = "time")]
    time_offset_datetime: time::OffsetDateTime,
    #[orm(auto_create)]
    created_at: i64,
    #[orm(auto_update)]
    updated_at: i64,
    #[orm(soft_delete)]
    deleted_at: Option<i64>,
    #[orm(version)]
    version: i64,
}

#[derive(Debug, Clone, PartialEq, FromRow, Model)]
#[orm(table = "afastorm_cross_backend_lookup", find_by(tenant_id, username))]
struct CrossBackendLookup {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(find_by)]
    email: String,
    tenant_id: i64,
    username: String,
    #[sqlx(skip)]
    #[orm(ignore)]
    local_cache: LocalCache,
}

#[derive(Debug, Model)]
#[orm(table = "afastorm_cross_backend_join_records")]
struct CrossBackendJoinRecord {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    owner_id: i64,
    label: String,
}

fn sample_model(name: &str) -> CrossBackendCompatibility {
    CrossBackendCompatibility {
        id: None,
        name: name.to_owned(),
        code: -123456,
        small_code: -17,
        large_code: 9_876_543_210,
        ratio: -1234.56789,
        score: 1.25,
        active: true,
        data: vec![0, 1, 127, 255],
        payload: serde_json::json!({
            "name": "afastorm",
            "enabled": true,
            "values": [1, null, "three"]
        }),
        optional_name: Some("optional".to_owned()),
        optional_payload: Some(serde_json::json!({"nested": [1, 2, 3]})),
        local_cache: LocalCache {
            value: format!("transient-{name}"),
        },
        #[cfg(feature = "uuid")]
        uuid: uuid::Uuid::from_u128(u128::from(NEXT_UUID.fetch_add(1, Ordering::Relaxed))),
        #[cfg(feature = "chrono")]
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 22).expect("valid date"),
        #[cfg(feature = "chrono")]
        time: chrono::NaiveTime::from_hms_opt(12, 49, 1).expect("valid time"),
        #[cfg(feature = "chrono")]
        timestamp: chrono::NaiveDate::from_ymd_opt(2026, 11, 22)
            .expect("valid date")
            .and_hms_opt(12, 49, 1)
            .expect("valid timestamp"),
        #[cfg(feature = "time")]
        time_date: time::Date::from_calendar_date(2026, time::Month::November, 22)
            .expect("valid date"),
        #[cfg(feature = "time")]
        time_clock: time::Time::from_hms(12, 49, 1).expect("valid time"),
        #[cfg(feature = "time")]
        time_datetime: time::PrimitiveDateTime::new(
            time::Date::from_calendar_date(2026, time::Month::November, 22).expect("valid date"),
            time::Time::from_hms(12, 49, 1).expect("valid time"),
        ),
        #[cfg(feature = "time")]
        time_offset_datetime: time::OffsetDateTime::from_unix_timestamp(1_700_000_000)
            .expect("valid timestamp"),
        created_at: 0,
        updated_at: 0,
        deleted_at: None,
        version: 0,
    }
}

async fn run_cross_backend<DB>(
    orm: Orm<DB>,
    cleanup_sql: &str,
    migration_up: &str,
    migration_down: &str,
) -> Result<()>
where
    DB: OrmDatabase,
    DB::SqlxArguments: Arguments<Database = DB> + sqlx::IntoArguments<DB>,
    for<'c> &'c mut DB::Connection: Executor<'c, Database = DB>,
    for<'r> CrossBackendCompatibility: FromRow<'r, DB::Row> + Send + Unpin,
    CrossBackendCompatibility: Model<DB>,
    CrossBackendLookup: Model<DB>,
    CrossBackendJoinRecord: Model<DB>,
    usize: sqlx::ColumnIndex<DB::Row>,
    i64: Clone
        + Send
        + Sync
        + 'static
        + Type<DB>
        + for<'q> Encode<'q, DB>
        + for<'r> sqlx::Decode<'r, DB>,
    Option<i64>: Clone
        + Send
        + Sync
        + 'static
        + Type<DB>
        + for<'q> Encode<'q, DB>
        + for<'r> sqlx::Decode<'r, DB>,
    String: Clone
        + Send
        + Sync
        + 'static
        + Type<DB>
        + for<'q> Encode<'q, DB>
        + for<'r> sqlx::Decode<'r, DB>,
    Option<String>: Type<DB> + for<'r> sqlx::Decode<'r, DB>,
{
    orm.query(cleanup_sql).execute().await?;
    orm.query("DROP TABLE IF EXISTS afastorm_cross_backend_lookup")
        .execute()
        .await?;
    orm.query("DROP TABLE IF EXISTS afastorm_cross_backend_join_records")
        .execute()
        .await?;
    let orm = orm.with_models(
        ModelRegistry::new()
            .register::<CrossBackendCompatibility>()
            .register::<CrossBackendLookup>()
            .register::<CrossBackendJoinRecord>()
            .index(
                afastorm::IndexDefinition::new(
                    "uq_cross_backend_lookup_tenant_row",
                    "afastorm_cross_backend_lookup",
                )
                .column("tenant_id")
                .column("id")
                .unique(),
            ),
    );
    let repo = orm.repo::<CrossBackendCompatibility>()?;
    let lookup_repo = orm.repo::<CrossBackendLookup>()?;
    orm.create_registered_tables().await?;
    lookup_repo
        .delete_where(CrossBackendLookup::id.gt(0_i64))
        .await?;
    let join_repo = orm.repo::<CrossBackendJoinRecord>()?;
    join_repo
        .delete_where(CrossBackendJoinRecord::id.gt(0_i64))
        .await?;

    let snapshot = orm.schema_snapshot()?;
    let compatibility_schema = snapshot
        .models
        .iter()
        .find(|model| model.table_name == "afastorm_cross_backend")
        .expect("cross-backend model is registered");
    assert!(
        compatibility_schema
            .fields
            .iter()
            .all(|field| field.column_name != "local_cache")
    );
    assert!(!compatibility_schema.create_sql.contains("local_cache"));
    assert!(
        snapshot
            .indexes
            .iter()
            .any(|index| index.name == "uq_cross_backend_lookup_tenant_row")
    );

    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| Error::Query(error.to_string()))?
        .as_nanos();
    let migration_version = format!("cross_{suffix}");
    orm.migrate(&[Migration {
        version: &migration_version,
        name: "cross-backend compatibility probe",
        up: &[migration_up],
    }])
    .await?;
    assert!(
        orm.migration_status()
            .await?
            .iter()
            .any(|migration| migration.version == migration_version)
    );
    assert!(orm.rollback(&migration_version, &[migration_down]).await?);
    assert!(
        orm.migration_status()
            .await?
            .iter()
            .all(|migration| migration.version != migration_version)
    );

    let mut model = sample_model("Ada Lovelace");
    repo.insert(&mut model).await?;
    assert_eq!(model.version, 1);
    let id = model.id.ok_or(Error::MissingPrimaryKey)?;

    let loaded = repo
        .find_by_id(id)
        .await?
        .ok_or_else(|| Error::Query("row not found".to_owned()))?;
    assert_eq!(loaded.name, model.name);
    assert_eq!(loaded.code, model.code);
    assert_eq!(loaded.small_code, model.small_code);
    assert_eq!(loaded.large_code, model.large_code);
    assert_eq!(loaded.ratio, model.ratio);
    assert_eq!(loaded.score, model.score);
    assert_eq!(loaded.active, model.active);
    assert_eq!(loaded.data, model.data);
    assert_eq!(loaded.payload, model.payload);
    assert_eq!(loaded.optional_name, model.optional_name);
    assert_eq!(loaded.optional_payload, model.optional_payload);
    assert_eq!(loaded.local_cache, LocalCache::default());
    #[cfg(feature = "uuid")]
    assert_eq!(loaded.uuid, model.uuid);
    #[cfg(feature = "chrono")]
    {
        assert_eq!(loaded.date, model.date);
        assert_eq!(loaded.time, model.time);
        assert_eq!(loaded.timestamp, model.timestamp);
    }
    #[cfg(feature = "time")]
    {
        assert_eq!(loaded.time_date, model.time_date);
        assert_eq!(loaded.time_clock, model.time_clock);
        assert_eq!(loaded.time_datetime, model.time_datetime);
        assert_eq!(loaded.time_offset_datetime, model.time_offset_datetime);
    }

    let looked_up = repo
        .first_where(CrossBackendCompatibility::name.eq::<DB>("Ada Lovelace".to_owned()))
        .await?
        .ok_or_else(|| Error::Query("row not found".to_owned()))?;
    assert_eq!(looked_up.id, model.id);
    assert_eq!(repo.count().await?, 1);
    assert_eq!(
        repo.count_where(CrossBackendCompatibility::deleted_at.is_null())
            .await?,
        1
    );
    let mut updated = loaded;
    updated.name = "Ada Byron Lovelace".to_owned();
    updated.optional_name = None;
    updated.optional_payload = None;
    updated.local_cache = LocalCache {
        value: "still transient".to_owned(),
    };
    repo.save(&mut updated).await?;
    assert_eq!(updated.version, 2);
    assert_eq!(
        repo.find_by_id(id)
            .await?
            .ok_or_else(|| Error::Query("row not found".to_owned()))?
            .name,
        "Ada Byron Lovelace"
    );

    let mut unlinked_model = sample_model("No joined row");
    unlinked_model.active = false;
    repo.insert(&mut unlinked_model).await?;
    assert_eq!(
        repo.count_where(CrossBackendCompatibility::active.is_false())
            .await?,
        1
    );
    let mut join_record = CrossBackendJoinRecord {
        id: None,
        owner_id: id,
        label: "cross-backend child".to_owned(),
    };
    join_repo.insert(&mut join_record).await?;
    let mut orphan_join_record = CrossBackendJoinRecord {
        id: None,
        owner_id: -1,
        label: "orphan".to_owned(),
    };
    join_repo.insert(&mut orphan_join_record).await?;
    let mut lookup = CrossBackendLookup {
        id: None,
        email: "ada@example.com".to_owned(),
        tenant_id: 7,
        username: "ada".to_owned(),
        local_cache: LocalCache {
            value: "not stored".to_owned(),
        },
    };
    let mut transaction = orm.begin().await?;
    transaction
        .repo::<CrossBackendLookup>()?
        .insert(&mut lookup)
        .await?;
    transaction.commit().await?;
    use CrossBackendLookupFindBy as _;
    let lookup_id = lookup.id.ok_or(Error::MissingPrimaryKey)?;
    assert_eq!(
        lookup_repo
            .find_by_email("ada@example.com".to_owned())
            .await?
            .and_then(|found| found.id),
        Some(lookup_id)
    );
    assert_eq!(
        lookup_repo
            .find_by_tenant_id_username(7, "ada".to_owned())
            .await?
            .and_then(|found| found.id),
        Some(lookup_id)
    );
    assert_eq!(
        lookup_repo
            .find_by_email("ada@example.com".to_owned())
            .await?
            .map(|found| found.local_cache),
        Some(LocalCache::default())
    );

    let joined = orm
        .select_from("afastorm_cross_backend")
        .select(afastorm::Field::new("afastorm_cross_backend.name"))
        .select(afastorm::Field::new(
            "afastorm_cross_backend_join_records.label",
        ))
        .join(
            "afastorm_cross_backend_join_records",
            "afastorm_cross_backend.id",
            "afastorm_cross_backend_join_records.owner_id",
        )
        .filter(afastorm::Field::new("afastorm_cross_backend.id").eq::<DB, i64>(id))
        .build()?;
    let joined_rows: Vec<(String, String)> = orm.fetch_all(&joined).await?;
    assert_eq!(
        joined_rows,
        vec![(
            "Ada Byron Lovelace".to_owned(),
            "cross-backend child".to_owned()
        )]
    );

    let left_joined = orm
        .select_from("afastorm_cross_backend")
        .select(afastorm::Field::new("afastorm_cross_backend.name"))
        .select(afastorm::Field::new(
            "afastorm_cross_backend_join_records.label",
        ))
        .left_join(
            "afastorm_cross_backend_join_records",
            "afastorm_cross_backend.id",
            "afastorm_cross_backend_join_records.owner_id",
        )
        .filter(afastorm::Field::new("afastorm_cross_backend.id").gte::<DB, i64>(id))
        .order_by_name("afastorm_cross_backend.id", SortDirection::Asc)
        .build()?;
    let left_joined_rows: Vec<(String, Option<String>)> = orm.fetch_all(&left_joined).await?;
    assert_eq!(
        left_joined_rows,
        vec![
            (
                "Ada Byron Lovelace".to_owned(),
                Some("cross-backend child".to_owned())
            ),
            ("No joined row".to_owned(), None)
        ]
    );

    let right_joined = orm
        .select_from("afastorm_cross_backend")
        .select(afastorm::Field::new("afastorm_cross_backend.name"))
        .select(afastorm::Field::new(
            "afastorm_cross_backend_join_records.label",
        ))
        .right_join(
            "afastorm_cross_backend_join_records",
            "afastorm_cross_backend.id",
            "afastorm_cross_backend_join_records.owner_id",
        )
        .order_by_name(
            "afastorm_cross_backend_join_records.label",
            SortDirection::Asc,
        )
        .build()?;
    let right_joined_rows: Vec<(Option<String>, String)> = orm.fetch_all(&right_joined).await?;
    assert_eq!(
        right_joined_rows,
        vec![
            (
                Some("Ada Byron Lovelace".to_owned()),
                "cross-backend child".to_owned()
            ),
            (None, "orphan".to_owned())
        ]
    );

    let page = repo
        .query()
        .filter(
            CrossBackendCompatibility::active
                .is_true()
                .and(CrossBackendCompatibility::name.eq("Ada Byron Lovelace".to_owned()))
                .or(CrossBackendCompatibility::name.eq("No joined row".to_owned())),
        )
        .order_by_name("name", SortDirection::Asc)
        .limit(1)
        .offset(1)
        .build()?;
    let page: Vec<CrossBackendCompatibility> = repo.fetch_all(&page).await?;
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].name, "No joined row");
    let asc_statement = repo
        .query()
        .order_by(CrossBackendCompatibility::id.asc())
        .limit(1)
        .build()?;
    let asc_rows: Vec<CrossBackendCompatibility> = repo.fetch_all(&asc_statement).await?;
    assert_eq!(asc_rows.len(), 1);
    let desc_statement = repo
        .query()
        .order_by(CrossBackendCompatibility::id.desc())
        .limit(1)
        .build()?;
    let desc_rows: Vec<CrossBackendCompatibility> = repo.fetch_all(&desc_statement).await?;
    assert_eq!(desc_rows.len(), 1);
    let names = vec!["Ada Byron Lovelace".to_owned(), "No joined row".to_owned()];
    assert_eq!(
        repo.count_where(CrossBackendCompatibility::name.in_values(names.clone()))
            .await?,
        2
    );
    assert_eq!(
        repo.count_where(
            CrossBackendCompatibility::name.not_in_values(vec!["No joined row".to_owned()]),
        )
        .await?,
        1
    );
    assert_eq!(
        repo.count_where(CrossBackendCompatibility::name.ilike("%ada%".to_owned()))
            .await?,
        1
    );
    let selected_count = repo
        .query()
        .select_count()
        .filter(CrossBackendCompatibility::name.in_values(names))
        .build()?;
    let selected_count: (i64,) = orm.fetch_one(&selected_count).await?;
    assert_eq!(selected_count.0, 2);
    assert_eq!(
        repo.count_where(
            CrossBackendCompatibility::name
                .eq("Ada Byron Lovelace".to_owned())
                .or(CrossBackendCompatibility::name.eq("No joined row".to_owned())),
        )
        .await?,
        2
    );

    let unlinked_id = unlinked_model.id.ok_or(Error::MissingPrimaryKey)?;
    assert_eq!(
        repo.soft_delete_where(CrossBackendCompatibility::id.eq(unlinked_id), 1_234_i64,)
            .await?,
        1
    );
    assert!(repo.find_by_id(unlinked_id).await?.is_none());
    let non_null_deleted_count = orm
        .select_from("afastorm_cross_backend")
        .select_count()
        .filter(CrossBackendCompatibility::deleted_at.is_not_null())
        .build()?;
    let non_null_deleted_count: (i64,) = orm.fetch_one(&non_null_deleted_count).await?;
    assert_eq!(non_null_deleted_count.0, 1);
    assert_eq!(repo.restore(unlinked_id).await?, 1);
    assert!(repo.find_by_id(unlinked_id).await?.is_some());
    repo.force_delete(unlinked_id).await?;

    let rollback_name = format!("rollback-{suffix}");
    let rollback_result = orm
        .transaction(async |transaction| {
            let mut rollback_model = sample_model(&rollback_name);
            transaction
                .repo::<CrossBackendCompatibility>()?
                .insert(&mut rollback_model)
                .await?;
            Err::<(), Error>(Error::Query("force rollback".to_owned()))
        })
        .await;
    assert!(rollback_result.is_err());
    assert!(
        repo.first_where(afastorm::Field::new("name").eq::<DB, String>(rollback_name),)
            .await?
            .is_none()
    );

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

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn sqlite_cross_backend_orm_compatibility() -> Result<()> {
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| Error::Query(error.to_string()))?
        .as_nanos();
    let table = format!("afastorm_cross_probe_{suffix}");
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:").await?;
    run_cross_backend(
        orm,
        "DROP TABLE IF EXISTS afastorm_cross_backend",
        &format!("CREATE TABLE IF NOT EXISTS \"{table}\" (\"id\" INTEGER PRIMARY KEY)"),
        &format!("DROP TABLE IF EXISTS \"{table}\""),
    )
    .await
}

#[cfg(feature = "postgres")]
#[tokio::test]
#[ignore = "requires AFASTORM_TEST_DATABASE_URL pointing to a dedicated PostgreSQL test database"]
async fn postgres_cross_backend_orm_compatibility()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let suffix = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let table = format!("afastorm_cross_probe_{suffix}");
    let url = std::env::var("AFASTORM_TEST_DATABASE_URL")?;
    let orm = Orm::<sqlx::Postgres>::connect(url).await?;
    run_cross_backend(
        orm,
        "DROP TABLE IF EXISTS \"afastorm_cross_backend\"",
        &format!("CREATE TABLE IF NOT EXISTS \"{table}\" (\"id\" BIGINT PRIMARY KEY)"),
        &format!("DROP TABLE IF EXISTS \"{table}\""),
    )
    .await
    .map_err(Into::into)
}

#[cfg(feature = "mysql")]
#[tokio::test]
#[ignore = "requires AFASTORM_MYSQL_TEST_DATABASE_URL pointing to a dedicated MySQL test database"]
async fn mysql_cross_backend_orm_compatibility()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let suffix = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let table = format!("afastorm_cross_probe_{suffix}");
    let url = std::env::var("AFASTORM_MYSQL_TEST_DATABASE_URL")?;
    let orm = Orm::<sqlx::MySql>::connect(url).await?;
    run_cross_backend(
        orm,
        "DROP TABLE IF EXISTS `afastorm_cross_backend`",
        &format!("CREATE TABLE IF NOT EXISTS `{table}` (`id` BIGINT PRIMARY KEY)"),
        &format!("DROP TABLE IF EXISTS `{table}`"),
    )
    .await
    .map_err(Into::into)
}
