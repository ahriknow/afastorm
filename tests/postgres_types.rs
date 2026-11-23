#![cfg(all(feature = "postgres", feature = "derive"))]

use afastorm::{Model, ModelRegistry, Orm, Result};
#[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
use std::net::IpAddr;

#[derive(Debug, Model)]
#[orm(table = "afastorm_postgres_all_scalar_types")]
struct PostgresScalarTypes {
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
    #[cfg(feature = "rust_decimal")]
    decimal: rust_decimal::Decimal,
    #[cfg(feature = "bigdecimal")]
    big_decimal: bigdecimal::BigDecimal,
    #[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
    ip_addr: IpAddr,
    #[cfg(feature = "ipnetwork")]
    ip_network: ipnetwork::IpNetwork,
    #[cfg(feature = "ipnet")]
    ip_net: ipnet::IpNet,
    #[cfg(feature = "mac_address")]
    mac_address: mac_address::MacAddress,
    #[cfg(feature = "bit-vec")]
    bit_vec: bit_vec::BitVec,
}

fn sample_model() -> PostgresScalarTypes {
    PostgresScalarTypes {
        id: None,
        boolean: true,
        small_int: -17,
        integer: -123456,
        big_int: 9_876_543_210,
        real: 1.25,
        double: -1234.56789,
        text: "PostgreSQL text".to_owned(),
        bytes: vec![0, 1, 255],
        optional_small_int: None,
        json: serde_json::json!({
            "name": "afastorm",
            "enabled": true,
            "values": [1, null, "two"]
        }),
        optional_boolean: Some(false),
        optional_json: Some(serde_json::json!({"nullable": true, "nested": [1, 2]})),
        #[cfg(feature = "uuid")]
        uuid: uuid::Uuid::parse_str("d9428888-122b-11e1-b85c-61cd3cbb3210").expect("valid UUID"),
        #[cfg(feature = "chrono")]
        chrono_date: chrono::NaiveDate::from_ymd_opt(2026, 11, 5).expect("valid date"),
        #[cfg(feature = "chrono")]
        chrono_time: chrono::NaiveTime::from_hms_micro_opt(9, 0, 1, 234_567).expect("valid time"),
        #[cfg(feature = "chrono")]
        chrono_datetime: chrono::NaiveDate::from_ymd_opt(2026, 11, 5)
            .expect("valid date")
            .and_hms_micro_opt(9, 0, 1, 234_567)
            .expect("valid datetime"),
        #[cfg(feature = "chrono")]
        chrono_datetime_utc: "2026-11-05T09:00:01.234567Z"
            .parse()
            .expect("valid UTC datetime"),
        #[cfg(feature = "chrono")]
        chrono_datetime_fixed: "2026-11-05T09:00:01.234567+05:30"
            .parse()
            .expect("valid fixed-offset datetime"),
        #[cfg(feature = "time")]
        time_date: time::Date::from_calendar_date(2026, time::Month::November, 5)
            .expect("valid date"),
        #[cfg(feature = "time")]
        time_time: time::Time::from_hms_micro(9, 0, 1, 234_567).expect("valid time"),
        #[cfg(feature = "time")]
        time_datetime: time::PrimitiveDateTime::new(
            time::Date::from_calendar_date(2026, time::Month::November, 5).expect("valid date"),
            time::Time::from_hms_micro(9, 0, 1, 234_567).expect("valid time"),
        ),
        #[cfg(feature = "time")]
        time_datetime_utc: time::OffsetDateTime::from_unix_timestamp_nanos(
            1_793_869_201_234_567_000,
        )
        .expect("valid UTC datetime"),
        #[cfg(feature = "rust_decimal")]
        decimal: "123456789.123456789".parse().expect("valid decimal"),
        #[cfg(feature = "bigdecimal")]
        big_decimal: "987654321.987654321".parse().expect("valid big decimal"),
        #[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
        ip_addr: "203.0.113.8".parse().expect("valid IP address"),
        #[cfg(feature = "ipnetwork")]
        ip_network: "192.168.10.0/24".parse().expect("valid network"),
        #[cfg(feature = "ipnet")]
        ip_net: "2001:db8::/32".parse().expect("valid network"),
        #[cfg(feature = "mac_address")]
        mac_address: "01:23:45:67:89:ab".parse().expect("valid MAC address"),
        #[cfg(feature = "bit-vec")]
        bit_vec: bit_vec::BitVec::from_fn(5, |index| index % 2 == 0),
    }
}

async fn connect_test_database() -> Result<Orm> {
    let url = std::env::var("AFASTORM_TEST_DATABASE_URL")
        .map_err(|error| afastorm::Error::Config(error.to_string()))?;
    Orm::connect(url).await
}

#[tokio::test]
#[ignore = "requires AFASTORM_TEST_DATABASE_URL pointing to a dedicated PostgreSQL test database"]
async fn postgres_roundtrips_all_supported_scalar_model_types() -> Result<()> {
    let orm = connect_test_database()
        .await?
        .with_models(ModelRegistry::new().register::<PostgresScalarTypes>());
    let repository = orm.repo::<PostgresScalarTypes>()?;
    repository.create_table().await?;

    let mut expected = sample_model();
    repository.insert(&mut expected).await?;
    let id = expected.id.expect("generated PostgreSQL identity");
    let stored = repository
        .find_by_id(id)
        .await?
        .expect("inserted PostgreSQL row");

    assert_eq!(stored.boolean, expected.boolean);
    assert_eq!(stored.small_int, expected.small_int);
    assert_eq!(stored.integer, expected.integer);
    assert_eq!(stored.big_int, expected.big_int);
    assert_eq!(stored.real, expected.real);
    assert_eq!(stored.double, expected.double);
    assert_eq!(stored.text, expected.text);
    assert_eq!(stored.bytes, expected.bytes);
    assert_eq!(stored.optional_small_int, expected.optional_small_int);
    assert_eq!(stored.json, expected.json);
    assert_eq!(stored.optional_boolean, expected.optional_boolean);
    assert_eq!(stored.optional_json, expected.optional_json);
    #[cfg(feature = "uuid")]
    assert_eq!(stored.uuid, expected.uuid);
    #[cfg(feature = "chrono")]
    {
        assert_eq!(stored.chrono_date, expected.chrono_date);
        assert_eq!(stored.chrono_time, expected.chrono_time);
        assert_eq!(stored.chrono_datetime, expected.chrono_datetime);
        assert_eq!(stored.chrono_datetime_utc, expected.chrono_datetime_utc);
        assert_eq!(stored.chrono_datetime_fixed, expected.chrono_datetime_fixed);
    }
    #[cfg(feature = "time")]
    {
        assert_eq!(stored.time_date, expected.time_date);
        assert_eq!(stored.time_time, expected.time_time);
        assert_eq!(stored.time_datetime, expected.time_datetime);
        assert_eq!(stored.time_datetime_utc, expected.time_datetime_utc);
    }
    #[cfg(feature = "rust_decimal")]
    assert_eq!(stored.decimal, expected.decimal);
    #[cfg(feature = "bigdecimal")]
    assert_eq!(stored.big_decimal, expected.big_decimal);
    #[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
    assert_eq!(stored.ip_addr, expected.ip_addr);
    #[cfg(feature = "ipnetwork")]
    assert_eq!(stored.ip_network, expected.ip_network);
    #[cfg(feature = "ipnet")]
    assert_eq!(stored.ip_net, expected.ip_net);
    #[cfg(feature = "mac_address")]
    assert_eq!(stored.mac_address, expected.mac_address);
    #[cfg(feature = "bit-vec")]
    assert_eq!(stored.bit_vec, expected.bit_vec);

    expected.optional_small_int = Some(42);
    expected.optional_boolean = None;
    expected.optional_json = None;
    repository.update(&mut expected, None).await?;
    let stored = repository
        .find_by_id(id)
        .await?
        .expect("updated PostgreSQL row");
    assert_eq!(stored.optional_boolean, None);
    assert_eq!(stored.optional_json, None);
    assert_eq!(stored.optional_small_int, Some(42));
    repository.force_delete(id).await?;
    Ok(())
}
