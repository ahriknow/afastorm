use crate::Field;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SchemaSnapshot {
    pub format_version: u32,
    pub driver: String,
    pub models: Vec<SchemaModel>,
    #[serde(default)]
    pub indexes: Vec<SchemaIndex>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SchemaIndex {
    pub name: String,
    pub create_sql: String,
    pub drop_sql: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndexDefinition {
    pub table_name: String,
    pub name: String,
    pub columns: Vec<IndexColumn>,
    pub unique: bool,
    pub predicates: Vec<IndexPredicate>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndexColumn {
    pub name: String,
    pub descending: bool,
    pub operator_class: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IndexPredicate {
    IsNull(String),
    IsNotNull(String),
    IsTrue(String),
    IsFalse(String),
}

impl IndexDefinition {
    pub fn new(name: impl Into<String>, table_name: impl Into<String>) -> Self {
        Self {
            table_name: table_name.into(),
            name: name.into(),
            columns: Vec::new(),
            unique: false,
            predicates: Vec::new(),
        }
    }

    pub fn column(mut self, name: impl Into<String>) -> Self {
        self.columns.push(IndexColumn {
            name: name.into(),
            descending: false,
            operator_class: None,
        });
        self
    }

    pub fn column_desc(mut self, name: impl Into<String>) -> Self {
        self.columns.push(IndexColumn {
            name: name.into(),
            descending: true,
            operator_class: None,
        });
        self
    }

    pub fn column_with_operator_class(
        mut self,
        name: impl Into<String>,
        operator_class: impl Into<String>,
    ) -> Self {
        self.columns.push(IndexColumn {
            name: name.into(),
            descending: false,
            operator_class: Some(operator_class.into()),
        });
        self
    }

    pub fn unique(mut self) -> Self {
        self.unique = true;
        self
    }

    pub fn where_null(mut self, column: impl Into<String>) -> Self {
        self.predicates.push(IndexPredicate::IsNull(column.into()));
        self
    }

    pub fn where_not_null(mut self, column: impl Into<String>) -> Self {
        self.predicates
            .push(IndexPredicate::IsNotNull(column.into()));
        self
    }

    pub fn where_true(mut self, column: impl Into<String>) -> Self {
        self.predicates.push(IndexPredicate::IsTrue(column.into()));
        self
    }

    pub fn where_false(mut self, column: impl Into<String>) -> Self {
        self.predicates.push(IndexPredicate::IsFalse(column.into()));
        self
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SchemaModel {
    pub table_name: String,
    pub create_sql: String,
    pub fields: Vec<SchemaField>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SchemaField {
    pub column_name: String,
    pub definition: String,
    pub nullable: bool,
    #[serde(default)]
    pub unique: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldType {
    Bool,
    I16,
    I32,
    I64,
    F32,
    F64,
    String,
    Bytes,
    Json,
    Uuid,
    Date,
    Time,
    Timestamp,
    TimestampTz,
    Numeric,
    BigNumeric,
    IpAddr,
    IpNetwork,
    IpNet,
    MacAddress,
    BitVec,
    PostgresArray,
    PostgresRange,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldDefault {
    Bool(bool),
    Integer(i64),
    String(&'static str),
    Json(&'static str),
    Uuid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FieldInfo {
    pub rust_name: &'static str,
    pub column_name: &'static str,
    pub field_type: FieldType,
    pub nullable: bool,
    pub primary_key: bool,
    pub auto_increment: bool,
    pub unique: bool,
    pub soft_delete: bool,
    pub version: bool,
    pub auto_create: bool,
    pub auto_update: bool,
    pub default: Option<FieldDefault>,
    pub generated_lowercase_of: Option<&'static str>,
    pub postgres_type: Option<&'static str>,
    pub varchar_length: Option<u16>,
    pub text: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelInfo {
    pub rust_name: &'static str,
    pub table_name: &'static str,
    pub fields: &'static [FieldInfo],
    pub primary_key: Option<&'static str>,
    pub soft_delete_field: Option<&'static str>,
    pub version_field: Option<&'static str>,
    pub ignore_migration: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelIndexInfo {
    pub name: &'static str,
    pub columns: &'static [&'static str],
    pub unique: bool,
}

pub trait ModelMetadata: Send + Sync + 'static {
    const INFO: ModelInfo;
    const INDEXES: &'static [ModelIndexInfo] = &[];
}

pub trait Model<DB: crate::OrmDatabase>: ModelMetadata {
    fn from_orm_row(row: &DB::Row) -> crate::Result<Self>
    where
        Self: Sized;

    fn values(&self) -> Vec<(&'static str, crate::BindValue<DB>)>;

    fn primary_key_value(&self) -> Option<crate::BindValue<DB>>;

    fn primary_key_is_none(&self) -> bool {
        false
    }

    fn set_generated_primary_key(&mut self, id: i64);

    fn version_value(&self) -> Option<i64> {
        None
    }

    fn increment_version(&mut self) {}

    fn initialize(&mut self) {}

    fn generated_primary_key(&self) -> bool {
        Self::INFO.fields.iter().any(|field| {
            field.primary_key && field.auto_increment && self.primary_key_value().is_none()
        })
    }

    fn field(name: &'static str) -> Field {
        Field::new(name)
    }
}
