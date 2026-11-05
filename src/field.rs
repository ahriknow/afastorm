use crate::{Error, Result};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    I16(i16),
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    String(String),
    Bytes(Vec<u8>),
    Json(serde_json::Value),
    #[cfg(feature = "uuid")]
    Uuid(uuid::Uuid),
    #[cfg(feature = "chrono")]
    ChronoDate(chrono::NaiveDate),
    #[cfg(feature = "chrono")]
    ChronoTime(chrono::NaiveTime),
    #[cfg(feature = "chrono")]
    ChronoDateTime(chrono::NaiveDateTime),
    #[cfg(feature = "chrono")]
    ChronoDateTimeUtc(chrono::DateTime<chrono::Utc>),
    #[cfg(feature = "chrono")]
    ChronoDateTimeFixed(chrono::DateTime<chrono::FixedOffset>),
    #[cfg(feature = "time")]
    TimeDate(time::Date),
    #[cfg(feature = "time")]
    TimeTime(time::Time),
    #[cfg(feature = "time")]
    TimePrimitiveDateTime(time::PrimitiveDateTime),
    #[cfg(feature = "time")]
    TimeOffsetDateTime(time::OffsetDateTime),
    #[cfg(feature = "rust_decimal")]
    Decimal(rust_decimal::Decimal),
    #[cfg(feature = "bigdecimal")]
    BigDecimal(bigdecimal::BigDecimal),
    #[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
    IpAddr(std::net::IpAddr),
    #[cfg(feature = "ipnetwork")]
    IpNetwork(ipnetwork::IpNetwork),
    #[cfg(feature = "ipnet")]
    IpNet(ipnet::IpNet),
    #[cfg(feature = "mac_address")]
    MacAddress(mac_address::MacAddress),
    #[cfg(feature = "bit-vec")]
    BitVec(bit_vec::BitVec),
    #[cfg(feature = "postgres")]
    PostgresArray {
        element_type: String,
        text: String,
        is_null: bool,
    },
    #[cfg(feature = "postgres")]
    PostgresRange {
        range_type: String,
        text: String,
        is_null: bool,
    },
    Null(crate::FieldType),
}

impl Value {
    pub(crate) fn field_type(&self) -> crate::FieldType {
        match self {
            Self::Bool(_) => crate::FieldType::Bool,
            Self::I16(_) => crate::FieldType::I16,
            Self::I32(_) => crate::FieldType::I32,
            Self::I64(_) => crate::FieldType::I64,
            Self::F32(_) => crate::FieldType::F32,
            Self::F64(_) => crate::FieldType::F64,
            Self::String(_) => crate::FieldType::String,
            Self::Bytes(_) => crate::FieldType::Bytes,
            Self::Json(_) => crate::FieldType::Json,
            #[cfg(feature = "uuid")]
            Self::Uuid(_) => crate::FieldType::Uuid,
            #[cfg(feature = "chrono")]
            Self::ChronoDate(_) => crate::FieldType::Date,
            #[cfg(feature = "chrono")]
            Self::ChronoTime(_) => crate::FieldType::Time,
            #[cfg(feature = "chrono")]
            Self::ChronoDateTime(_) => crate::FieldType::Timestamp,
            #[cfg(feature = "chrono")]
            Self::ChronoDateTimeUtc(_) | Self::ChronoDateTimeFixed(_) => {
                crate::FieldType::TimestampTz
            }
            #[cfg(feature = "time")]
            Self::TimeDate(_) => crate::FieldType::Date,
            #[cfg(feature = "time")]
            Self::TimeTime(_) => crate::FieldType::Time,
            #[cfg(feature = "time")]
            Self::TimePrimitiveDateTime(_) => crate::FieldType::Timestamp,
            #[cfg(feature = "time")]
            Self::TimeOffsetDateTime(_) => crate::FieldType::TimestampTz,
            #[cfg(feature = "rust_decimal")]
            Self::Decimal(_) => crate::FieldType::Numeric,
            #[cfg(feature = "bigdecimal")]
            Self::BigDecimal(_) => crate::FieldType::BigNumeric,
            #[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
            Self::IpAddr(_) => crate::FieldType::IpAddr,
            #[cfg(feature = "ipnetwork")]
            Self::IpNetwork(_) => crate::FieldType::IpNetwork,
            #[cfg(feature = "ipnet")]
            Self::IpNet(_) => crate::FieldType::IpNet,
            #[cfg(feature = "mac_address")]
            Self::MacAddress(_) => crate::FieldType::MacAddress,
            #[cfg(feature = "bit-vec")]
            Self::BitVec(_) => crate::FieldType::BitVec,
            #[cfg(feature = "postgres")]
            Self::PostgresArray { .. } => crate::FieldType::PostgresArray,
            #[cfg(feature = "postgres")]
            Self::PostgresRange { .. } => crate::FieldType::PostgresRange,
            Self::Null(field_type) => *field_type,
        }
    }
}

pub trait IntoValue {
    fn into_value(self) -> Value;

    fn null_type() -> crate::FieldType;

    fn null_value() -> Value {
        Value::Null(Self::null_type())
    }
}

impl IntoValue for Value {
    fn into_value(self) -> Value {
        self
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::String
    }
}

impl IntoValue for bool {
    fn into_value(self) -> Value {
        Value::Bool(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::Bool
    }
}

impl IntoValue for i16 {
    fn into_value(self) -> Value {
        Value::I16(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::I16
    }
}

impl IntoValue for i32 {
    fn into_value(self) -> Value {
        Value::I32(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::I32
    }
}

impl IntoValue for f32 {
    fn into_value(self) -> Value {
        Value::F32(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::F32
    }
}

impl IntoValue for i64 {
    fn into_value(self) -> Value {
        Value::I64(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::I64
    }
}

impl IntoValue for Vec<u8> {
    fn into_value(self) -> Value {
        Value::Bytes(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::Bytes
    }
}

impl IntoValue for &[u8] {
    fn into_value(self) -> Value {
        Value::Bytes(self.to_vec())
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::Bytes
    }
}

impl IntoValue for f64 {
    fn into_value(self) -> Value {
        Value::F64(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::F64
    }
}

impl IntoValue for String {
    fn into_value(self) -> Value {
        Value::String(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::String
    }
}

impl IntoValue for &str {
    fn into_value(self) -> Value {
        Value::String(self.to_owned())
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::String
    }
}

impl IntoValue for serde_json::Value {
    fn into_value(self) -> Value {
        Value::Json(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::Json
    }
}

impl IntoValue for &serde_json::Value {
    fn into_value(self) -> Value {
        Value::Json(self.clone())
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::Json
    }
}

#[cfg(feature = "uuid")]
impl IntoValue for uuid::Uuid {
    fn into_value(self) -> Value {
        Value::Uuid(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::Uuid
    }
}

#[cfg(feature = "chrono")]
macro_rules! impl_chrono_into_value {
    ($ty:ty, $variant:ident, $field_type:ident) => {
        impl IntoValue for $ty {
            fn into_value(self) -> Value {
                Value::$variant(self)
            }

            fn null_type() -> crate::FieldType {
                crate::FieldType::$field_type
            }
        }
    };
}

#[cfg(feature = "chrono")]
impl_chrono_into_value!(chrono::NaiveDate, ChronoDate, Date);
#[cfg(feature = "chrono")]
impl_chrono_into_value!(chrono::NaiveTime, ChronoTime, Time);
#[cfg(feature = "chrono")]
impl_chrono_into_value!(chrono::NaiveDateTime, ChronoDateTime, Timestamp);
#[cfg(feature = "chrono")]
impl_chrono_into_value!(
    chrono::DateTime<chrono::Utc>,
    ChronoDateTimeUtc,
    TimestampTz
);
#[cfg(feature = "chrono")]
impl_chrono_into_value!(
    chrono::DateTime<chrono::FixedOffset>,
    ChronoDateTimeFixed,
    TimestampTz
);

#[cfg(feature = "time")]
macro_rules! impl_time_into_value {
    ($ty:ty, $variant:ident, $field_type:ident) => {
        impl IntoValue for $ty {
            fn into_value(self) -> Value {
                Value::$variant(self)
            }

            fn null_type() -> crate::FieldType {
                crate::FieldType::$field_type
            }
        }
    };
}

#[cfg(feature = "time")]
impl_time_into_value!(time::Date, TimeDate, Date);
#[cfg(feature = "time")]
impl_time_into_value!(time::Time, TimeTime, Time);
#[cfg(feature = "time")]
impl_time_into_value!(time::PrimitiveDateTime, TimePrimitiveDateTime, Timestamp);
#[cfg(feature = "time")]
impl_time_into_value!(time::OffsetDateTime, TimeOffsetDateTime, TimestampTz);

#[cfg(feature = "rust_decimal")]
impl IntoValue for rust_decimal::Decimal {
    fn into_value(self) -> Value {
        Value::Decimal(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::Numeric
    }
}

#[cfg(feature = "bigdecimal")]
impl IntoValue for bigdecimal::BigDecimal {
    fn into_value(self) -> Value {
        Value::BigDecimal(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::BigNumeric
    }
}

#[cfg(feature = "ipnetwork")]
impl IntoValue for ipnetwork::IpNetwork {
    fn into_value(self) -> Value {
        Value::IpNetwork(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::IpNetwork
    }
}

#[cfg(any(feature = "ipnetwork", feature = "ipnet"))]
impl IntoValue for std::net::IpAddr {
    fn into_value(self) -> Value {
        Value::IpAddr(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::IpAddr
    }
}

#[cfg(feature = "ipnet")]
impl IntoValue for ipnet::IpNet {
    fn into_value(self) -> Value {
        Value::IpNet(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::IpNet
    }
}

#[cfg(feature = "mac_address")]
impl IntoValue for mac_address::MacAddress {
    fn into_value(self) -> Value {
        Value::MacAddress(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::MacAddress
    }
}

#[cfg(feature = "bit-vec")]
impl IntoValue for bit_vec::BitVec {
    fn into_value(self) -> Value {
        Value::BitVec(self)
    }

    fn null_type() -> crate::FieldType {
        crate::FieldType::BitVec
    }
}

impl<T: IntoValue> IntoValue for Option<T> {
    fn into_value(self) -> Value {
        self.map(IntoValue::into_value)
            .unwrap_or_else(T::null_value)
    }

    fn null_type() -> crate::FieldType {
        T::null_type()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operator {
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
    Like,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JsonOperator {
    Eq,
    Ne,
    Contains,
    HasKey,
    HasAnyKeys,
    HasAllKeys,
    Gt,
    Gte,
    Lt,
    Lte,
    Like,
    StartsWith,
    EndsWith,
    StringContains,
}

impl Operator {
    pub(crate) fn sql(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Ne => "<>",
            Self::Gt => ">",
            Self::Gte => ">=",
            Self::Lt => "<",
            Self::Lte => "<=",
            Self::Like => "LIKE",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SortDirection {
    Asc,
    Desc,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Field {
    name: &'static str,
}

impl Field {
    pub const fn new(name: &'static str) -> Self {
        Self { name }
    }

    pub const fn name(self) -> &'static str {
        self.name
    }

    pub fn eq(self, value: impl IntoValue) -> Condition {
        Condition::Compare(self, Operator::Eq, value.into_value())
    }

    pub fn ne(self, value: impl IntoValue) -> Condition {
        Condition::Compare(self, Operator::Ne, value.into_value())
    }

    pub fn gt(self, value: impl IntoValue) -> Condition {
        Condition::Compare(self, Operator::Gt, value.into_value())
    }

    pub fn gte(self, value: impl IntoValue) -> Condition {
        Condition::Compare(self, Operator::Gte, value.into_value())
    }

    pub fn lt(self, value: impl IntoValue) -> Condition {
        Condition::Compare(self, Operator::Lt, value.into_value())
    }

    pub fn lte(self, value: impl IntoValue) -> Condition {
        Condition::Compare(self, Operator::Lte, value.into_value())
    }

    pub fn like(self, value: impl IntoValue) -> Condition {
        Condition::Compare(self, Operator::Like, value.into_value())
    }

    pub fn is_null(self) -> Condition {
        Condition::IsNull(self, true)
    }

    pub fn is_not_null(self) -> Condition {
        Condition::IsNull(self, false)
    }

    pub fn is_true(self) -> Condition {
        self.eq(true)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelField<T> {
    field: Field,
    _type: std::marker::PhantomData<fn() -> T>,
}

impl<T> ModelField<T> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            field: Field::new(name),
            _type: std::marker::PhantomData,
        }
    }

    pub const fn name(self) -> &'static str {
        self.field.name()
    }

    pub const fn untyped(self) -> Field {
        self.field
    }

    pub const fn asc(self) -> OrderBy {
        OrderBy::new(self.field, SortDirection::Asc)
    }

    pub const fn desc(self) -> OrderBy {
        OrderBy::new(self.field, SortDirection::Desc)
    }
}

impl<T: IntoValue> ModelField<T> {
    pub fn eq(self, value: T) -> Condition {
        self.field.eq(value)
    }

    pub fn ne(self, value: T) -> Condition {
        self.field.ne(value)
    }

    pub fn gt(self, value: T) -> Condition {
        self.field.gt(value)
    }

    pub fn gte(self, value: T) -> Condition {
        self.field.gte(value)
    }

    pub fn lt(self, value: T) -> Condition {
        self.field.lt(value)
    }

    pub fn lte(self, value: T) -> Condition {
        self.field.lte(value)
    }

    pub fn like(self, value: T) -> Condition {
        self.field.like(value)
    }

    pub fn is_null(self) -> Condition {
        self.field.is_null()
    }

    pub fn is_not_null(self) -> Condition {
        self.field.is_not_null()
    }
}

impl ModelField<bool> {
    pub fn is_true(self) -> Condition {
        self.field.is_true()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OrderBy {
    field: Field,
    direction: SortDirection,
}

impl OrderBy {
    pub const fn new(field: Field, direction: SortDirection) -> Self {
        Self { field, direction }
    }

    pub const fn field(self) -> Field {
        self.field
    }

    pub const fn direction(self) -> SortDirection {
        self.direction
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    Compare(Field, Operator, Value),
    IsNull(Field, bool),
    JsonLookup(Field, &'static [&'static str], JsonOperator, Value),
    And(Box<Condition>, Box<Condition>),
    Or(Box<Condition>, Box<Condition>),
}

impl Condition {
    pub fn and(self, other: Self) -> Self {
        Self::And(Box::new(self), Box::new(other))
    }

    pub fn or(self, other: Self) -> Self {
        Self::Or(Box::new(self), Box::new(other))
    }

    pub fn json_lookup(
        field: Field,
        path: &'static [&'static str],
        operator: JsonOperator,
        value: Value,
    ) -> Self {
        Self::JsonLookup(field, path, operator, value)
    }

    pub(crate) fn render(
        &self,
        dialect: &dyn crate::Dialect,
        binds: &mut Vec<Value>,
    ) -> Result<String> {
        match self {
            Self::Compare(field, operator, value) => {
                let column = dialect.quote_identifier(field.name())?;
                if matches!(value, Value::Null(_)) {
                    let is_null = *operator == Operator::Eq;
                    return Ok(format!(
                        "{column} IS {}NULL",
                        if is_null { "" } else { "NOT " }
                    ));
                }
                binds.push(value.clone());
                Ok(format!(
                    "{column} {} {}",
                    operator.sql(),
                    dialect.placeholder_for_value(binds.len(), value)?
                ))
            }
            Self::IsNull(field, is_null) => Ok(format!(
                "{} IS {}NULL",
                dialect.quote_identifier(field.name())?,
                if *is_null { "" } else { "NOT " }
            )),
            Self::JsonLookup(field, path, operator, value) => {
                dialect.render_json_lookup(field.name(), path, *operator, value, binds)
            }
            Self::And(left, right) | Self::Or(left, right) => {
                let joiner = if matches!(self, Self::And(_, _)) {
                    " AND "
                } else {
                    " OR "
                };
                Ok(format!(
                    "({}{}{})",
                    left.render(dialect, binds)?,
                    joiner,
                    right.render(dialect, binds)?
                ))
            }
        }
    }
}

pub(crate) fn validate_identifier(dialect: &dyn crate::Dialect, name: &str) -> Result<String> {
    dialect
        .quote_identifier(name)
        .map_err(|_| Error::InvalidIdentifier(name.to_owned()))
}
