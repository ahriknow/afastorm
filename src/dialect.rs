use crate::{Error, FieldInfo, FieldType, JsonOperator, Result, Value};

pub trait Dialect: Send + Sync + 'static {
    fn name(&self) -> &'static str;
    fn quote_identifier(&self, identifier: &str) -> Result<String>;
    fn placeholder(&self, index: usize) -> String;
    fn placeholder_for(&self, index: usize, _: FieldType) -> String {
        self.placeholder(index)
    }

    fn placeholder_for_value(&self, index: usize, value: &Value) -> Result<String> {
        Ok(self.placeholder_for(index, value.field_type()))
    }
    fn column_type(&self, field_type: FieldType) -> &'static str;
    fn column_type_for_field(&self, field: &FieldInfo) -> Result<String> {
        Ok(self.column_type(field.field_type).to_owned())
    }
    fn auto_increment_primary_key(&self) -> &'static str;
    fn boolean_default(&self, value: bool) -> &'static str;
    fn current_value(&self, _: FieldType) -> &'static str {
        "CURRENT_TIMESTAMP"
    }

    fn render_json_lookup(
        &self,
        _: &str,
        _: &[&str],
        _: JsonOperator,
        _: &Value,
        _: &mut Vec<Value>,
    ) -> Result<String> {
        Err(Error::Query(format!(
            "JSON path queries are not supported by the `{}` dialect",
            self.name()
        )))
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SqliteDialect;

#[derive(Clone, Copy, Debug, Default)]
pub struct PostgresDialect;

fn quote_identifier(identifier: &str) -> Result<String> {
    if identifier.is_empty()
        || !identifier
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(Error::InvalidIdentifier(identifier.to_owned()));
    }
    Ok(format!("\"{identifier}\""))
}

impl Dialect for SqliteDialect {
    fn name(&self) -> &'static str {
        "sqlite"
    }

    fn quote_identifier(&self, identifier: &str) -> Result<String> {
        quote_identifier(identifier)
    }

    fn placeholder(&self, _: usize) -> String {
        "?".to_owned()
    }

    fn column_type(&self, field_type: FieldType) -> &'static str {
        match field_type {
            FieldType::Bool | FieldType::I16 | FieldType::I32 | FieldType::I64 => "INTEGER",
            FieldType::F32 | FieldType::F64 => "REAL",
            FieldType::String => "TEXT",
            FieldType::Json => "TEXT",
            FieldType::Bytes => "BLOB",
            FieldType::Uuid => "TEXT",
            FieldType::Date | FieldType::Time | FieldType::Timestamp | FieldType::TimestampTz => {
                "TEXT"
            }
            FieldType::Numeric
            | FieldType::BigNumeric
            | FieldType::IpAddr
            | FieldType::IpNetwork
            | FieldType::IpNet
            | FieldType::MacAddress
            | FieldType::BitVec
            | FieldType::PostgresArray
            | FieldType::PostgresRange => "TEXT",
        }
    }

    fn auto_increment_primary_key(&self) -> &'static str {
        "INTEGER PRIMARY KEY AUTOINCREMENT"
    }

    fn boolean_default(&self, value: bool) -> &'static str {
        if value { "1" } else { "0" }
    }

    fn current_value(&self, field_type: FieldType) -> &'static str {
        match field_type {
            FieldType::Bool => "1",
            FieldType::I16 | FieldType::I32 | FieldType::I64 => {
                "CAST(strftime('%s', 'now') AS INTEGER)"
            }
            FieldType::F32 | FieldType::F64 => "((julianday('now') - 2440587.5) * 86400.0)",
            FieldType::String
            | FieldType::Uuid
            | FieldType::Date
            | FieldType::Time
            | FieldType::Timestamp
            | FieldType::TimestampTz => "CURRENT_TIMESTAMP",
            FieldType::Json => "json_quote(CURRENT_TIMESTAMP)",
            FieldType::Bytes | FieldType::Numeric | FieldType::BigNumeric => {
                "CAST(strftime('%s', 'now') AS TEXT)"
            }
            FieldType::IpAddr
            | FieldType::IpNetwork
            | FieldType::IpNet
            | FieldType::MacAddress
            | FieldType::BitVec
            | FieldType::PostgresArray
            | FieldType::PostgresRange => "CURRENT_TIMESTAMP",
        }
    }

    fn render_json_lookup(
        &self,
        column: &str,
        path: &[&str],
        operator: JsonOperator,
        value: &Value,
        binds: &mut Vec<Value>,
    ) -> Result<String> {
        crate::query::render_sqlite_json_lookup(self, column, path, operator, value, binds)
    }
}

impl Dialect for PostgresDialect {
    fn name(&self) -> &'static str {
        "postgres"
    }

    fn quote_identifier(&self, identifier: &str) -> Result<String> {
        quote_identifier(identifier)
    }

    fn placeholder(&self, index: usize) -> String {
        format!("${index}")
    }

    fn column_type(&self, field_type: FieldType) -> &'static str {
        match field_type {
            FieldType::Bool => "BOOLEAN",
            FieldType::I16 => "SMALLINT",
            FieldType::I32 => "INTEGER",
            FieldType::I64 => "BIGINT",
            FieldType::F32 => "REAL",
            FieldType::F64 => "DOUBLE PRECISION",
            FieldType::String => "TEXT",
            FieldType::Json => "JSONB",
            FieldType::Bytes => "BYTEA",
            FieldType::Uuid => "UUID",
            FieldType::Date => "DATE",
            FieldType::Time => "TIME",
            FieldType::Timestamp => "TIMESTAMP",
            FieldType::TimestampTz => "TIMESTAMPTZ",
            FieldType::Numeric => "NUMERIC",
            FieldType::BigNumeric => "NUMERIC",
            FieldType::IpAddr | FieldType::IpNetwork | FieldType::IpNet => "INET",
            FieldType::MacAddress => "MACADDR",
            FieldType::BitVec => "BIT VARYING",
            FieldType::PostgresArray | FieldType::PostgresRange => "TEXT",
        }
    }

    fn column_type_for_field(&self, field: &FieldInfo) -> Result<String> {
        match field.postgres_type {
            Some(postgres_type) if valid_postgres_type(postgres_type) => {
                Ok(postgres_type.to_owned())
            }
            Some(_) => Err(Error::Query(
                "invalid PostgreSQL model field type".to_owned(),
            )),
            None => Ok(self.column_type(field.field_type).to_owned()),
        }
    }

    fn placeholder_for_value(&self, index: usize, value: &Value) -> Result<String> {
        #[cfg(feature = "postgres")]
        let placeholder = self.placeholder(index);
        match value {
            #[cfg(feature = "postgres")]
            Value::PostgresArray { element_type, .. } if valid_postgres_type(element_type) => {
                Ok(format!("{placeholder}::{element_type}[]"))
            }
            #[cfg(feature = "postgres")]
            Value::PostgresArray { .. } => Err(Error::Query(
                "invalid PostgreSQL array element type".to_owned(),
            )),
            #[cfg(feature = "postgres")]
            Value::PostgresRange { range_type, .. } if valid_postgres_type(range_type) => {
                Ok(format!("{placeholder}::{range_type}"))
            }
            #[cfg(feature = "postgres")]
            Value::PostgresRange { .. } => {
                Err(Error::Query("invalid PostgreSQL range type".to_owned()))
            }
            _ => Ok(self.placeholder_for(index, value.field_type())),
        }
    }

    fn placeholder_for(&self, index: usize, field_type: FieldType) -> String {
        match field_type {
            FieldType::Json => format!("{}::JSONB", self.placeholder(index)),
            FieldType::Numeric | FieldType::BigNumeric => {
                format!("{}::NUMERIC", self.placeholder(index))
            }
            FieldType::Date => format!("{}::DATE", self.placeholder(index)),
            FieldType::Time => format!("{}::TIME", self.placeholder(index)),
            FieldType::Timestamp => format!("{}::TIMESTAMP", self.placeholder(index)),
            FieldType::TimestampTz => format!("{}::TIMESTAMPTZ", self.placeholder(index)),
            _ => self.placeholder(index),
        }
    }

    fn auto_increment_primary_key(&self) -> &'static str {
        "BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY"
    }

    fn boolean_default(&self, value: bool) -> &'static str {
        if value { "TRUE" } else { "FALSE" }
    }

    fn current_value(&self, field_type: FieldType) -> &'static str {
        match field_type {
            FieldType::Bool => "TRUE",
            FieldType::I16 => "EXTRACT(EPOCH FROM CURRENT_TIMESTAMP)::SMALLINT",
            FieldType::I32 => "EXTRACT(EPOCH FROM CURRENT_TIMESTAMP)::INTEGER",
            FieldType::I64 => "EXTRACT(EPOCH FROM CURRENT_TIMESTAMP)::BIGINT",
            FieldType::F32 => "EXTRACT(EPOCH FROM CURRENT_TIMESTAMP)::REAL",
            FieldType::F64 => "EXTRACT(EPOCH FROM CURRENT_TIMESTAMP)::DOUBLE PRECISION",
            FieldType::String => "CURRENT_TIMESTAMP::TEXT",
            FieldType::Date => "CURRENT_DATE",
            FieldType::Time => "LOCALTIME",
            FieldType::Timestamp => "LOCALTIMESTAMP",
            FieldType::TimestampTz => "CURRENT_TIMESTAMP",
            FieldType::Json => "to_jsonb(CURRENT_TIMESTAMP::TEXT)",
            FieldType::Numeric | FieldType::BigNumeric => {
                "EXTRACT(EPOCH FROM CURRENT_TIMESTAMP)::NUMERIC"
            }
            FieldType::Bytes
            | FieldType::Uuid
            | FieldType::IpAddr
            | FieldType::IpNetwork
            | FieldType::IpNet
            | FieldType::MacAddress
            | FieldType::BitVec
            | FieldType::PostgresArray
            | FieldType::PostgresRange => "CURRENT_TIMESTAMP::TEXT",
        }
    }

    fn render_json_lookup(
        &self,
        column: &str,
        path: &[&str],
        operator: JsonOperator,
        value: &Value,
        binds: &mut Vec<Value>,
    ) -> Result<String> {
        crate::query::render_postgres_json_lookup(self, column, path, operator, value, binds)
    }
}

fn valid_postgres_type(type_name: &str) -> bool {
    let array_element = type_name.strip_suffix("[]");
    let type_name = array_element.unwrap_or(type_name).to_ascii_uppercase();
    matches!(
        type_name.as_str(),
        "BOOL"
            | "BOOLEAN"
            | "CHAR"
            | "\"CHAR\""
            | "INT2"
            | "SMALLINT"
            | "INT4"
            | "INTEGER"
            | "INT8"
            | "BIGINT"
            | "FLOAT4"
            | "REAL"
            | "FLOAT8"
            | "DOUBLE PRECISION"
            | "TEXT"
            | "VARCHAR"
            | "JSON"
            | "JSONB"
            | "UUID"
            | "DATE"
            | "TIME"
            | "TIMESTAMP"
            | "TIMESTAMPTZ"
            | "INTERVAL"
            | "NUMERIC"
            | "INET"
            | "CIDR"
            | "MACADDR"
            | "BIT"
            | "BIT VARYING"
            | "VARBIT"
            | "INT4RANGE"
            | "INT8RANGE"
            | "DATERANGE"
            | "TSRANGE"
            | "TSTZRANGE"
            | "NUMRANGE"
    )
}
