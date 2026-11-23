#![cfg(all(feature = "mysql", feature = "derive"))]

use afastorm::{Model, ModelRegistry, Orm};

#[derive(Debug, Model)]
#[orm(table = "afastorm_mysql_scalar_types")]
struct MysqlScalarTypes {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    boolean: bool,
    small_int: i16,
    integer: i32,
    big_int: i64,
    real: f32,
    double: f64,
    text: String,
    #[orm(length = 512)]
    title: String,
    #[orm(text)]
    description: String,
    bytes: Vec<u8>,
    json: serde_json::Value,
    optional_boolean: Option<bool>,
    optional_json: Option<serde_json::Value>,
    #[cfg(feature = "uuid")]
    uuid: uuid::Uuid,
    #[cfg(feature = "chrono")]
    chrono_date: chrono::NaiveDate,
    #[cfg(feature = "chrono")]
    chrono_time: chrono::NaiveTime,
    #[cfg(feature = "chrono")]
    chrono_datetime: chrono::NaiveDateTime,
    #[cfg(feature = "time")]
    time_date: time::Date,
    #[cfg(feature = "time")]
    time_time: time::Time,
    #[cfg(feature = "time")]
    time_datetime: time::PrimitiveDateTime,
    #[cfg(feature = "time")]
    time_datetime_utc: time::OffsetDateTime,
    #[cfg(feature = "rust_decimal")]
    decimal: rust_decimal::Decimal,
    #[cfg(feature = "bigdecimal")]
    big_decimal: bigdecimal::BigDecimal,
}

async fn connect_test_database() -> Result<Orm<sqlx::MySql>, afastorm::Error> {
    let url = std::env::var("AFASTORM_MYSQL_TEST_DATABASE_URL")
        .map_err(|error| afastorm::Error::Config(error.to_string()))?;
    Orm::<sqlx::MySql>::connect(url).await
}

#[tokio::test]
#[ignore = "requires AFASTORM_MYSQL_TEST_DATABASE_URL pointing to a dedicated MySQL test database"]
async fn mysql_roundtrips_supported_scalar_model_types() -> Result<(), Box<dyn std::error::Error>> {
    let orm = connect_test_database()
        .await?
        .with_models(ModelRegistry::new().register::<MysqlScalarTypes>());
    let repo = orm.repo::<MysqlScalarTypes>()?;
    repo.create_table().await?;
    orm.query("TRUNCATE TABLE `afastorm_mysql_scalar_types`")
        .execute()
        .await?;

    let mut model = MysqlScalarTypes {
        id: None,
        boolean: true,
        small_int: -17,
        integer: -123456,
        big_int: 9_876_543_210,
        real: 1.25,
        double: -1234.56789,
        text: "MySQL text".to_owned(),
        title: "MySQL title".repeat(20),
        description: "MySQL description".repeat(30),
        bytes: vec![0, 1, 255],
        json: serde_json::json!({"name": "afastorm", "enabled": true}),
        optional_boolean: Some(false),
        optional_json: Some(serde_json::json!({"nullable": true})),
        #[cfg(feature = "uuid")]
        uuid: uuid::Uuid::from_u128(0xd942_8888_122b_11e1_b85c_61cd_3cbb_3210),
        #[cfg(feature = "chrono")]
        chrono_date: chrono::NaiveDate::from_ymd_opt(2026, 11, 22).expect("valid date"),
        #[cfg(feature = "chrono")]
        chrono_time: chrono::NaiveTime::from_hms_opt(12, 49, 1).expect("valid time"),
        #[cfg(feature = "chrono")]
        chrono_datetime: chrono::NaiveDate::from_ymd_opt(2026, 11, 22)
            .expect("valid date")
            .and_hms_opt(12, 49, 1)
            .expect("valid timestamp"),
        #[cfg(feature = "time")]
        time_date: time::Date::from_calendar_date(2026, time::Month::November, 22)
            .expect("valid date"),
        #[cfg(feature = "time")]
        time_time: time::Time::from_hms(12, 49, 1).expect("valid time"),
        #[cfg(feature = "time")]
        time_datetime: time::PrimitiveDateTime::new(
            time::Date::from_calendar_date(2026, time::Month::November, 22).expect("valid date"),
            time::Time::from_hms(12, 49, 1).expect("valid time"),
        ),
        #[cfg(feature = "time")]
        time_datetime_utc: time::OffsetDateTime::from_unix_timestamp(1_793_869_200)
            .expect("valid timestamp"),
        #[cfg(feature = "rust_decimal")]
        decimal: rust_decimal::Decimal::new(12345, 2),
        #[cfg(feature = "bigdecimal")]
        big_decimal: bigdecimal::BigDecimal::from(12345) / bigdecimal::BigDecimal::from(100),
    };
    repo.insert(&mut model).await?;
    let id = model.id.ok_or("MySQL identity missing")?;
    let stored = repo.find_by_id(id).await?.ok_or("row missing")?;
    assert_eq!(stored.boolean, model.boolean);
    assert_eq!(stored.small_int, model.small_int);
    assert_eq!(stored.integer, model.integer);
    assert_eq!(stored.big_int, model.big_int);
    assert_eq!(stored.real, model.real);
    assert_eq!(stored.double, model.double);
    assert_eq!(stored.text, model.text);
    assert_eq!(stored.title, model.title);
    assert_eq!(stored.description, model.description);
    assert_eq!(stored.bytes, model.bytes);
    assert_eq!(stored.json, model.json);
    assert_eq!(stored.optional_boolean, model.optional_boolean);
    assert_eq!(stored.optional_json, model.optional_json);
    #[cfg(feature = "uuid")]
    assert_eq!(stored.uuid, model.uuid);
    #[cfg(feature = "chrono")]
    {
        assert_eq!(stored.chrono_date, model.chrono_date);
        assert_eq!(stored.chrono_time, model.chrono_time);
        assert_eq!(stored.chrono_datetime, model.chrono_datetime);
    }
    #[cfg(feature = "time")]
    {
        assert_eq!(stored.time_date, model.time_date);
        assert_eq!(stored.time_time, model.time_time);
        assert_eq!(stored.time_datetime, model.time_datetime);
        assert_eq!(stored.time_datetime_utc, model.time_datetime_utc);
    }
    #[cfg(feature = "rust_decimal")]
    assert_eq!(stored.decimal, model.decimal);
    #[cfg(feature = "bigdecimal")]
    assert_eq!(stored.big_decimal, model.big_decimal);

    model.optional_boolean = None;
    model.optional_json = None;
    repo.update(&mut model, None).await?;
    let updated = repo.find_by_id(id).await?.ok_or("updated row missing")?;
    assert_eq!(updated.optional_boolean, None);
    assert_eq!(updated.optional_json, None);
    repo.force_delete(id).await?;
    Ok(())
}
