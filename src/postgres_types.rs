use std::{
    fmt::Display,
    ops::{Bound, Deref, Range, RangeInclusive},
};

use sqlx::{
    Decode, Row, Type, TypeInfo,
    postgres::{PgHasArrayType, PgRow, Postgres},
};

use crate::{Error, IntoValue, OrmDecode, OrmFromRow, OrmRow, Result, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct PgArray<T>(pub Vec<T>);

impl<T> From<Vec<T>> for PgArray<T> {
    fn from(values: Vec<T>) -> Self {
        Self(values)
    }
}

impl<T> PgArray<T> {
    pub fn new(values: Vec<T>) -> Self {
        Self(values)
    }

    pub fn into_inner(self) -> Vec<T> {
        self.0
    }
}

pub trait PgArrayElement: PgHasArrayType + Type<Postgres> {
    fn postgres_type() -> String;
    fn encode_array_element(&self) -> Option<String>;
}

macro_rules! impl_pg_array_display {
    ($($type:ty),+ $(,)?) => {
        $(
            impl PgArrayElement for $type {
                fn postgres_type() -> String {
                    <$type as Type<Postgres>>::type_info().name().to_owned()
                }

                fn encode_array_element(&self) -> Option<String> {
                    Some(self.to_string())
                }
            }
        )+
    };
}

impl_pg_array_display!(bool, i16, i32, i64, f32, f64, String);
impl_pg_array_display!(serde_json::Value);

impl PgArrayElement for i8 {
    fn postgres_type() -> String {
        "\"CHAR\"".to_owned()
    }

    fn encode_array_element(&self) -> Option<String> {
        Some(self.to_string())
    }
}

impl PgArrayElement for sqlx::postgres::types::PgInterval {
    fn postgres_type() -> String {
        "interval".to_owned()
    }

    fn encode_array_element(&self) -> Option<String> {
        Some(format!(
            "{} mons {} days {} microseconds",
            self.months, self.days, self.microseconds
        ))
    }
}

#[cfg(feature = "uuid")]
impl_pg_array_display!(uuid::Uuid);
#[cfg(feature = "chrono")]
impl_pg_array_display!(
    chrono::NaiveDate,
    chrono::NaiveTime,
    chrono::NaiveDateTime,
    chrono::DateTime<chrono::Utc>,
    chrono::DateTime<chrono::FixedOffset>
);
#[cfg(feature = "time")]
impl_pg_array_display!(
    time::Date,
    time::Time,
    time::PrimitiveDateTime,
    time::OffsetDateTime
);
#[cfg(feature = "rust_decimal")]
impl_pg_array_display!(rust_decimal::Decimal);
#[cfg(feature = "bigdecimal")]
impl_pg_array_display!(bigdecimal::BigDecimal);
#[cfg(feature = "ipnetwork")]
impl_pg_array_display!(ipnetwork::IpNetwork);
#[cfg(feature = "ipnet")]
impl_pg_array_display!(ipnet::IpNet);
#[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
impl_pg_array_display!(std::net::IpAddr);
#[cfg(feature = "mac_address")]
impl_pg_array_display!(mac_address::MacAddress);

#[cfg(feature = "bit-vec")]
impl PgArrayElement for bit_vec::BitVec {
    fn postgres_type() -> String {
        <Self as Type<Postgres>>::type_info().name().to_owned()
    }

    fn encode_array_element(&self) -> Option<String> {
        Some(self.iter().map(|bit| if bit { '1' } else { '0' }).collect())
    }
}

impl<T: PgArrayElement> PgArrayElement for Option<T> {
    fn postgres_type() -> String {
        T::postgres_type()
    }

    fn encode_array_element(&self) -> Option<String> {
        self.as_ref().and_then(PgArrayElement::encode_array_element)
    }
}

fn quote_array_element(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

impl<T> IntoValue for PgArray<T>
where
    T: PgArrayElement,
{
    fn into_value(self) -> Value {
        let element_type = T::postgres_type();
        let text = format!(
            "{{{}}}",
            self.0
                .iter()
                .map(|value| {
                    value
                        .encode_array_element()
                        .map_or_else(|| "NULL".to_owned(), |value| quote_array_element(&value))
                })
                .collect::<Vec<_>>()
                .join(",")
        );
        Value::PostgresArray {
            element_type,
            text,
            is_null: false,
        }
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::PostgresArray
    }

    fn null_value() -> Value {
        Value::PostgresArray {
            element_type: T::postgres_type(),
            text: String::new(),
            is_null: true,
        }
    }
}

impl<T> OrmDecode for PgArray<T>
where
    for<'row> Vec<T>: Decode<'row, Postgres> + Type<Postgres>,
{
    fn decode(row: &OrmRow, column: &str) -> Result<Self> {
        match row {
            OrmRow::Postgres(row) => Ok(Self(row.try_get(column)?)),
            #[cfg(feature = "sqlite")]
            OrmRow::Sqlite(_) => Err(Error::UnsupportedFieldType("PostgreSQL array")),
            OrmRow::Custom(_) => Err(Error::UnsupportedFieldType("PostgreSQL array")),
        }
    }
}

impl<T> OrmFromRow for PgArray<T>
where
    T: Send + Unpin,
    for<'row> Vec<T>: Decode<'row, Postgres> + Type<Postgres>,
{
    #[cfg(feature = "sqlite")]
    fn from_sqlite_row(_: &sqlx::sqlite::SqliteRow) -> std::result::Result<Self, sqlx::Error> {
        Err(sqlx::Error::Decode(
            "PostgreSQL array used with SQLite".into(),
        ))
    }

    fn from_postgres_row(row: &PgRow) -> std::result::Result<Self, sqlx::Error> {
        row.try_get(0).map(Self)
    }

    fn from_custom_row(_: &sqlx::any::AnyRow) -> std::result::Result<Self, sqlx::Error> {
        Err(sqlx::Error::Decode(
            "PostgreSQL array used with SQLx Any".into(),
        ))
    }
}

pub trait PgRangeElement: Type<Postgres> + Display {
    const RANGE_TYPE: &'static str;
}

macro_rules! impl_range_element {
    ($ty:ty, $range:literal) => {
        impl PgRangeElement for $ty {
            const RANGE_TYPE: &'static str = $range;
        }
    };
}

impl_range_element!(i32, "INT4RANGE");
impl_range_element!(i64, "INT8RANGE");

#[cfg(feature = "chrono")]
impl_range_element!(chrono::NaiveDate, "DATERANGE");
#[cfg(feature = "chrono")]
impl_range_element!(chrono::NaiveDateTime, "TSRANGE");
#[cfg(feature = "chrono")]
impl_range_element!(chrono::DateTime<chrono::Utc>, "TSTZRANGE");
#[cfg(feature = "chrono")]
impl_range_element!(chrono::DateTime<chrono::FixedOffset>, "TSTZRANGE");
#[cfg(feature = "time")]
impl_range_element!(time::Date, "DATERANGE");
#[cfg(feature = "time")]
impl_range_element!(time::PrimitiveDateTime, "TSRANGE");
#[cfg(feature = "time")]
impl_range_element!(time::OffsetDateTime, "TSTZRANGE");
#[cfg(feature = "rust_decimal")]
impl_range_element!(rust_decimal::Decimal, "NUMRANGE");
#[cfg(feature = "bigdecimal")]
impl_range_element!(bigdecimal::BigDecimal, "NUMRANGE");

fn quote_range_bound(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn range_bound<T: Display>(bound: Bound<T>) -> (char, String) {
    match bound {
        Bound::Included(value) => ('[', quote_range_bound(&value.to_string())),
        Bound::Excluded(value) => ('(', quote_range_bound(&value.to_string())),
        Bound::Unbounded => ('(', String::new()),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PgRange<T>(pub sqlx::postgres::types::PgRange<T>);

impl<T> PgRange<T> {
    pub fn new(start: Bound<T>, end: Bound<T>) -> Self {
        Self(sqlx::postgres::types::PgRange { start, end })
    }

    pub fn into_inner(self) -> sqlx::postgres::types::PgRange<T> {
        self.0
    }
}

impl<T> From<Range<T>> for PgRange<T> {
    fn from(value: Range<T>) -> Self {
        Self(value.into())
    }
}

impl<T> From<RangeInclusive<T>> for PgRange<T> {
    fn from(value: RangeInclusive<T>) -> Self {
        Self(value.into())
    }
}

impl<T> Deref for PgRange<T> {
    type Target = sqlx::postgres::types::PgRange<T>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T: PgRangeElement> IntoValue for PgRange<T> {
    fn into_value(self) -> Value {
        let (left, start) = range_bound(self.0.start);
        let (right, end) = range_bound(self.0.end);
        let right = if right == '(' { ')' } else { ']' };
        Value::PostgresRange {
            range_type: T::RANGE_TYPE.to_owned(),
            text: format!("{left}{start},{end}{right}"),
            is_null: false,
        }
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::PostgresRange
    }

    fn null_value() -> Value {
        Value::PostgresRange {
            range_type: T::RANGE_TYPE.to_owned(),
            text: String::new(),
            is_null: true,
        }
    }
}

impl<T> OrmDecode for PgRange<T>
where
    for<'row> sqlx::postgres::types::PgRange<T>: Decode<'row, Postgres> + Type<Postgres>,
{
    fn decode(row: &OrmRow, column: &str) -> Result<Self> {
        match row {
            OrmRow::Postgres(row) => Ok(Self(row.try_get(column)?)),
            #[cfg(feature = "sqlite")]
            OrmRow::Sqlite(_) => Err(Error::UnsupportedFieldType("PostgreSQL range")),
            OrmRow::Custom(_) => Err(Error::UnsupportedFieldType("PostgreSQL range")),
        }
    }
}

impl<T> OrmFromRow for PgRange<T>
where
    T: Send + Unpin,
    for<'row> sqlx::postgres::types::PgRange<T>: Decode<'row, Postgres> + Type<Postgres>,
{
    #[cfg(feature = "sqlite")]
    fn from_sqlite_row(_: &sqlx::sqlite::SqliteRow) -> std::result::Result<Self, sqlx::Error> {
        Err(sqlx::Error::Decode(
            "PostgreSQL range used with SQLite".into(),
        ))
    }

    fn from_postgres_row(row: &PgRow) -> std::result::Result<Self, sqlx::Error> {
        row.try_get(0).map(Self)
    }

    fn from_custom_row(_: &sqlx::any::AnyRow) -> std::result::Result<Self, sqlx::Error> {
        Err(sqlx::Error::Decode(
            "PostgreSQL range used with SQLx Any".into(),
        ))
    }
}
