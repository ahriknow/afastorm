use crate::Field;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SchemaSnapshot {
    pub format_version: u32,
    pub driver: String,
    pub models: Vec<SchemaModel>,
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
    pub admin_label: Option<&'static str>,
    pub admin_list: bool,
    pub admin_detail: bool,
    pub admin_create: bool,
    pub admin_update: bool,
    pub admin_filter: bool,
    pub admin_search: bool,
    pub admin_readonly: bool,
    pub admin_hidden: bool,
    pub postgres_type: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelInfo {
    pub rust_name: &'static str,
    pub table_name: &'static str,
    pub fields: &'static [FieldInfo],
    pub primary_key: Option<&'static str>,
    pub soft_delete_field: Option<&'static str>,
    pub version_field: Option<&'static str>,
    pub admin_label: Option<&'static str>,
    pub admin_enabled: bool,
    pub admin_list: bool,
    pub admin_detail: bool,
    pub admin_create: bool,
    pub admin_update: bool,
    pub admin_delete: bool,
}

pub trait Model: Send + Sync + 'static {
    const INFO: ModelInfo;

    fn from_orm_row(row: &crate::OrmRow) -> crate::Result<Self>
    where
        Self: Sized;

    fn values(&self) -> Vec<(&'static str, crate::Value)>;

    fn primary_key_value(&self) -> Option<crate::Value>;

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
