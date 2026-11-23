#![cfg(all(feature = "sqlite", feature = "derive"))]

use afastorm::{Model, ModelRegistry, Orm, Result};

#[derive(Debug, Clone, PartialEq, serde::Deserialize, serde::Serialize)]
struct AuditPayload {
    timestamp: i64,
    actor_tid: String,
    actor_id: i64,
}

#[derive(Debug, Model)]
#[orm(table = "custom_json_roundtrip")]
struct CustomJsonRoundtrip {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(json)]
    required: sqlx::types::Json<AuditPayload>,
    #[orm(json)]
    optional: Option<sqlx::types::Json<AuditPayload>>,
}

#[derive(Debug, Model)]
#[orm(table = "custom_json_soft_delete")]
struct CustomJsonSoftDelete {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(json, soft_delete)]
    deleted_at: Option<sqlx::types::Json<AuditPayload>>,
}

#[derive(Debug, Model)]
#[orm(table = "sqlx_type_roundtrips")]
struct SqlxTypeRoundtrip {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    boolean: bool,
    small_int: i16,
    integer: i32,
    big_int: i64,
    real: f32,
    double: f64,
    text: String,
    bytes: Vec<u8>,
    optional_small_int: Option<i16>,
    json: serde_json::Value,
    optional_json: Option<serde_json::Value>,
    #[cfg(feature = "uuid")]
    uuid: uuid::Uuid,
    #[cfg(feature = "chrono")]
    chrono_date: chrono::NaiveDate,
    #[cfg(feature = "chrono")]
    chrono_time: chrono::NaiveTime,
    #[cfg(feature = "chrono")]
    chrono_datetime: chrono::NaiveDateTime,
    #[cfg(feature = "chrono")]
    chrono_datetime_utc: chrono::DateTime<chrono::Utc>,
    #[cfg(feature = "chrono")]
    chrono_datetime_fixed: chrono::DateTime<chrono::FixedOffset>,
    #[cfg(feature = "time")]
    time_date: time::Date,
    #[cfg(feature = "time")]
    time_time: time::Time,
    #[cfg(feature = "time")]
    time_datetime: time::PrimitiveDateTime,
    #[cfg(feature = "time")]
    time_datetime_utc: time::OffsetDateTime,
}

#[tokio::test]
async fn sqlite_roundtrips_custom_json_model_types() -> Result<()> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(
            ModelRegistry::new()
                .register::<CustomJsonRoundtrip>()
                .register::<CustomJsonSoftDelete>(),
        );
    let repo = orm.repo::<CustomJsonRoundtrip>()?;
    repo.create_table().await?;

    let payload = AuditPayload {
        timestamp: 1_798_876_800_123,
        actor_tid: "d9428888-122b-11e1-b85c-61cd3cbb3210".to_owned(),
        actor_id: 42,
    };
    let mut model = CustomJsonRoundtrip {
        id: None,
        required: sqlx::types::Json(payload.clone()),
        optional: Some(sqlx::types::Json(payload.clone())),
    };

    repo.insert(&mut model).await?;
    let stored = repo
        .find_by_id(model.id.expect("generated id"))
        .await?
        .expect("inserted row");
    assert_eq!(stored.required.0, payload);
    assert_eq!(stored.optional.map(|value| value.0), Some(payload.clone()));

    model.optional = None;
    repo.update(&mut model, None).await?;
    let updated = repo
        .find_by_id(model.id.expect("generated id"))
        .await?
        .expect("updated row");
    assert!(updated.optional.is_none());
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_with_preserves_custom_json_marker() -> Result<()> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(ModelRegistry::new().register::<CustomJsonSoftDelete>());
    let repo = orm.repo::<CustomJsonSoftDelete>()?;
    repo.create_table().await?;

    let mut model = CustomJsonSoftDelete {
        id: None,
        deleted_at: None,
    };
    repo.insert(&mut model).await?;
    let id = model.id.expect("generated id");
    let marker = sqlx::types::Json(AuditPayload {
        timestamp: 1_798_876_800_123,
        actor_tid: "d9428888-122b-11e1-b85c-61cd3cbb3210".to_owned(),
        actor_id: 42,
    });

    assert_eq!(repo.delete_with(id, marker.clone()).await?, 1);
    assert!(repo.find_by_id(id).await?.is_none());

    let statement = orm
        .select_from("custom_json_soft_delete")
        .select(CustomJsonSoftDelete::deleted_at.untyped())
        .filter(CustomJsonSoftDelete::id.eq(id))
        .build()?;
    let stored: Option<(Option<sqlx::types::Json<AuditPayload>>,)> =
        orm.fetch_optional(&statement).await?;
    assert_eq!(stored.expect("soft-deleted row").0, Some(marker));

    assert_eq!(repo.restore(id).await?, 1);
    let restored = repo.find_by_id(id).await?.expect("restored row");
    assert!(restored.deleted_at.is_none());

    let mut second_model = CustomJsonSoftDelete {
        id: None,
        deleted_at: None,
    };
    repo.insert(&mut second_model).await?;
    let second_id = second_model.id.expect("generated id");
    let bulk_marker = sqlx::types::Json(AuditPayload {
        timestamp: 1_798_876_800_456,
        actor_tid: "d9428888-122b-11e1-b85c-61cd3cbb3210".to_owned(),
        actor_id: 43,
    });
    assert_eq!(
        repo.soft_delete_where(CustomJsonSoftDelete::id.eq(second_id), bulk_marker.clone())
            .await?,
        1
    );
    assert!(repo.find_by_id(second_id).await?.is_none());
    let statement = orm
        .select_from("custom_json_soft_delete")
        .select(CustomJsonSoftDelete::deleted_at.untyped())
        .filter(CustomJsonSoftDelete::id.eq(second_id))
        .build()?;
    let stored: Option<(Option<sqlx::types::Json<AuditPayload>>,)> =
        orm.fetch_optional(&statement).await?;
    assert_eq!(stored.expect("bulk soft-deleted row").0, Some(bulk_marker));
    Ok(())
}

#[tokio::test]
async fn sqlite_roundtrips_all_supported_scalar_model_types() -> Result<()> {
    let orm = Orm::<sqlx::Sqlite>::connect("sqlite::memory:")
        .await?
        .with_models(ModelRegistry::new().register::<SqlxTypeRoundtrip>());
    let repo = orm.repo::<SqlxTypeRoundtrip>()?;
    repo.create_table().await?;

    let mut model = SqlxTypeRoundtrip {
        id: None,
        boolean: true,
        small_int: -17,
        integer: -123456,
        big_int: 9_876_543_210,
        real: 1.25,
        double: -1234.56789,
        text: "SQLite text".to_owned(),
        bytes: vec![0, 1, 255],
        optional_small_int: None,
        json: serde_json::json!({
            "name": "afastorm",
            "enabled": true,
            "values": [1, null, "two"]
        }),
        optional_json: Some(serde_json::json!({"nullable": true, "nested": [1, 2]})),
        #[cfg(feature = "uuid")]
        uuid: uuid::Uuid::parse_str("d9428888-122b-11e1-b85c-61cd3cbb3210").expect("valid UUID"),
        #[cfg(feature = "chrono")]
        chrono_date: chrono::NaiveDate::from_ymd_opt(2026, 11, 5).expect("valid date"),
        #[cfg(feature = "chrono")]
        chrono_time: chrono::NaiveTime::from_hms_opt(9, 0, 0).expect("valid time"),
        #[cfg(feature = "chrono")]
        chrono_datetime: chrono::NaiveDate::from_ymd_opt(2026, 11, 5)
            .expect("valid date")
            .and_hms_opt(9, 0, 0)
            .expect("valid datetime"),
        #[cfg(feature = "chrono")]
        chrono_datetime_utc: "2026-11-05T09:00:00Z".parse().expect("valid UTC datetime"),
        #[cfg(feature = "chrono")]
        chrono_datetime_fixed: "2026-11-05T09:00:00+05:30"
            .parse()
            .expect("valid fixed-offset datetime"),
        #[cfg(feature = "time")]
        time_date: time::Date::from_calendar_date(2026, time::Month::November, 5)
            .expect("valid date"),
        #[cfg(feature = "time")]
        time_time: time::Time::from_hms(9, 0, 0).expect("valid time"),
        #[cfg(feature = "time")]
        time_datetime: time::PrimitiveDateTime::new(
            time::Date::from_calendar_date(2026, time::Month::November, 5).expect("valid date"),
            time::Time::from_hms(9, 0, 0).expect("valid time"),
        ),
        #[cfg(feature = "time")]
        time_datetime_utc: time::OffsetDateTime::from_unix_timestamp(1_793_869_200)
            .expect("valid timestamp"),
    };

    repo.insert(&mut model).await?;
    let stored = repo
        .find_by_id(model.id.expect("generated id"))
        .await?
        .unwrap();
    assert!(stored.boolean);
    assert_eq!(stored.small_int, -17);
    assert_eq!(stored.integer, -123456);
    assert_eq!(stored.big_int, 9_876_543_210);
    assert_eq!(stored.real, 1.25);
    assert_eq!(stored.double, -1234.56789);
    assert_eq!(stored.text, "SQLite text");
    assert_eq!(stored.bytes, vec![0, 1, 255]);
    assert_eq!(stored.optional_small_int, None);
    assert_eq!(stored.json, model.json);
    assert_eq!(stored.optional_json, model.optional_json);
    #[cfg(feature = "uuid")]
    assert_eq!(stored.uuid, model.uuid);
    #[cfg(feature = "chrono")]
    {
        assert_eq!(stored.chrono_date, model.chrono_date);
        assert_eq!(stored.chrono_time, model.chrono_time);
        assert_eq!(stored.chrono_datetime, model.chrono_datetime);
        assert_eq!(stored.chrono_datetime_utc, model.chrono_datetime_utc);
        assert_eq!(stored.chrono_datetime_fixed, model.chrono_datetime_fixed);
    }
    #[cfg(feature = "time")]
    {
        assert_eq!(stored.time_date, model.time_date);
        assert_eq!(stored.time_time, model.time_time);
        assert_eq!(stored.time_datetime, model.time_datetime);
        assert_eq!(stored.time_datetime_utc, model.time_datetime_utc);
    }
    model.optional_small_int = Some(42);
    model.optional_json = None;
    repo.update(&mut model, None).await?;
    let updated = repo
        .find_by_id(model.id.expect("generated id"))
        .await?
        .unwrap();
    assert_eq!(updated.optional_small_int, Some(42));
    assert_eq!(updated.optional_json, None);
    Ok(())
}
