#![cfg(all(feature = "sqlite", feature = "derive"))]

use afastorm::{Model, ModelRegistry, Orm, Result};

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
    #[cfg(feature = "rust_decimal")]
    decimal: rust_decimal::Decimal,
    #[cfg(feature = "bigdecimal")]
    big_decimal: bigdecimal::BigDecimal,
    #[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
    ip_addr: std::net::IpAddr,
    #[cfg(feature = "ipnetwork")]
    ip_network: ipnetwork::IpNetwork,
    #[cfg(feature = "ipnet")]
    ip_net: ipnet::IpNet,
    #[cfg(feature = "mac_address")]
    mac_address: mac_address::MacAddress,
    #[cfg(feature = "bit-vec")]
    bit_vec: bit_vec::BitVec,
}

#[tokio::test]
async fn sqlite_roundtrips_all_supported_scalar_model_types() -> Result<()> {
    let orm = Orm::connect("sqlite::memory:")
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
    #[cfg(feature = "rust_decimal")]
    assert_eq!(stored.decimal, model.decimal);
    #[cfg(feature = "bigdecimal")]
    assert_eq!(stored.big_decimal, model.big_decimal);
    #[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
    assert_eq!(stored.ip_addr, model.ip_addr);
    #[cfg(feature = "ipnetwork")]
    assert_eq!(stored.ip_network, model.ip_network);
    #[cfg(feature = "ipnet")]
    assert_eq!(stored.ip_net, model.ip_net);
    #[cfg(feature = "mac_address")]
    assert_eq!(stored.mac_address, model.mac_address);
    #[cfg(feature = "bit-vec")]
    assert_eq!(stored.bit_vec, model.bit_vec);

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
