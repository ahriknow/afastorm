use std::marker::PhantomData;

use sqlx::{Arguments, Encode, Type, TypeInfo};

use crate::{Error, Result};

pub struct BindValue<DB: crate::OrmDatabase> {
    value: Box<dyn BindArgument<DB>>,
}

trait BindArgument<DB: crate::OrmDatabase>: Send + Sync {
    fn add(&self, arguments: &mut DB::SqlxArguments) -> Result<()>;
    fn postgres_cast(&self) -> Option<&'static str>;
    fn clone_box(&self) -> Box<dyn BindArgument<DB>>;
}

impl<DB: crate::OrmDatabase, T> BindArgument<DB> for T
where
    T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    DB::SqlxArguments: Arguments<Database = DB>,
{
    fn add(&self, arguments: &mut DB::SqlxArguments) -> Result<()> {
        arguments
            .add(self.clone())
            .map_err(|error| Error::Query(format!("could not bind query value: {error}")))
    }

    fn clone_box(&self) -> Box<dyn BindArgument<DB>> {
        Box::new(self.clone())
    }

    fn postgres_cast(&self) -> Option<&'static str> {
        postgres_cast::<DB, T>()
    }
}

impl<DB: crate::OrmDatabase> BindValue<DB>
where
    DB::SqlxArguments: Arguments<Database = DB>,
{
    pub fn new<T>(value: T) -> Self
    where
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        Self {
            value: Box::new(value),
        }
    }

    pub(crate) fn add(&self, arguments: &mut DB::SqlxArguments) -> Result<()> {
        self.value.add(arguments)
    }

    pub(crate) fn postgres_cast(&self) -> Option<&'static str> {
        self.value.postgres_cast()
    }

    pub(crate) fn placeholder(&self, dialect: &dyn crate::Dialect, index: usize) -> String {
        let placeholder = dialect.placeholder(index);
        match (dialect.name(), self.postgres_cast()) {
            ("postgres", Some(cast)) => format!("{placeholder}::{cast}"),
            _ => placeholder,
        }
    }
}

fn postgres_cast<DB, T>() -> Option<&'static str>
where
    DB: crate::OrmDatabase,
    T: Type<DB>,
{
    match T::type_info().name().to_ascii_uppercase().as_str() {
        "JSON" | "JSONB" => Some("JSONB"),
        "NUMERIC" => Some("NUMERIC"),
        "_BOOL" | "BOOL[]" | "BOOLEAN[]" => Some("BOOLEAN[]"),
        "_INT2" | "INT2[]" | "SMALLINT[]" => Some("SMALLINT[]"),
        "_INT4" | "INT4[]" | "INTEGER[]" => Some("INT4[]"),
        "_INT8" | "INT8[]" | "BIGINT[]" => Some("INT8[]"),
        "_FLOAT4" | "FLOAT4[]" | "REAL[]" => Some("REAL[]"),
        "_FLOAT8" | "FLOAT8[]" | "DOUBLE PRECISION[]" => Some("DOUBLE PRECISION[]"),
        "_TEXT" | "TEXT[]" => Some("TEXT[]"),
        "_UUID" | "UUID[]" => Some("UUID[]"),
        "INT4RANGE" => Some("INT4RANGE"),
        "INT8RANGE" => Some("INT8RANGE"),
        "NUMRANGE" => Some("NUMRANGE"),
        "DATERANGE" => Some("DATERANGE"),
        "TSRANGE" => Some("TSRANGE"),
        "TSTZRANGE" => Some("TSTZRANGE"),
        _ => None,
    }
}

impl<DB: crate::OrmDatabase> Clone for BindValue<DB> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone_box(),
        }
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
    ILike,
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
            Self::ILike => "LIKE",
        }
    }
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

    pub fn eq<DB, T>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        Condition::Compare(self, Operator::Eq, BindValue::new(value))
    }

    pub fn ne<DB, T>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        Condition::Compare(self, Operator::Ne, BindValue::new(value))
    }

    pub fn gt<DB, T>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        Condition::Compare(self, Operator::Gt, BindValue::new(value))
    }

    pub fn gte<DB, T>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        Condition::Compare(self, Operator::Gte, BindValue::new(value))
    }

    pub fn lt<DB, T>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        Condition::Compare(self, Operator::Lt, BindValue::new(value))
    }

    pub fn lte<DB, T>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        Condition::Compare(self, Operator::Lte, BindValue::new(value))
    }

    pub fn like<DB, T>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        Condition::Compare(self, Operator::Like, BindValue::new(value))
    }

    pub fn ilike<DB, T>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        Condition::Compare(self, Operator::ILike, BindValue::new(value))
    }

    pub fn in_values<DB, T>(self, values: impl IntoIterator<Item = T>) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        Condition::In(
            self,
            values.into_iter().map(BindValue::new).collect(),
            false,
        )
    }

    pub fn not_in_values<DB, T>(self, values: impl IntoIterator<Item = T>) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        Condition::In(self, values.into_iter().map(BindValue::new).collect(), true)
    }

    pub fn is_null<DB>(self) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
    {
        Condition::IsNull(self, true, PhantomData)
    }

    pub fn column_eq<DB>(self, other: &'static str) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
    {
        Condition::ColumnCompare(self, Operator::Eq, Field::new(other))
    }

    pub fn column_ne<DB>(self, other: &'static str) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
    {
        Condition::ColumnCompare(self, Operator::Ne, Field::new(other))
    }

    pub fn is_not_null<DB>(self) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
    {
        Condition::IsNull(self, false, PhantomData)
    }

    pub fn is_true<DB>(self) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
    {
        Condition::Compare(self, Operator::Eq, DB::bool_parameter(true))
    }

    pub fn is_false<DB>(self) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
    {
        Condition::Compare(self, Operator::Eq, DB::bool_parameter(false))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelField<T> {
    field: Field,
    _type: PhantomData<fn() -> T>,
}

impl<T> ModelField<T> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            field: Field::new(name),
            _type: PhantomData,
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

impl<T> ModelField<T> {
    pub fn eq<DB>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        self.field.eq(value)
    }

    pub fn ne<DB>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        self.field.ne(value)
    }

    pub fn gt<DB>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        self.field.gt(value)
    }

    pub fn gte<DB>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        self.field.gte(value)
    }

    pub fn lt<DB>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        self.field.lt(value)
    }

    pub fn lte<DB>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        self.field.lte(value)
    }

    pub fn in_values<DB>(self, values: impl IntoIterator<Item = T>) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        self.field.in_values(values)
    }

    pub fn not_in_values<DB>(self, values: impl IntoIterator<Item = T>) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        self.field.not_in_values(values)
    }

    pub fn like<DB>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        self.field.like(value)
    }

    pub fn ilike<DB>(self, value: T) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
        T: Clone + Send + Sync + 'static + Type<DB> + for<'q> Encode<'q, DB>,
    {
        self.field.ilike(value)
    }

    pub fn is_null<DB>(self) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
    {
        self.field.is_null()
    }

    pub fn is_not_null<DB>(self) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
    {
        self.field.is_not_null()
    }
}

impl ModelField<bool> {
    pub fn is_true<DB>(self) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
    {
        self.field.is_true()
    }

    pub fn is_false<DB>(self) -> Condition<DB>
    where
        DB: crate::OrmDatabase,
        DB::SqlxArguments: Arguments<Database = DB>,
    {
        self.field.is_false()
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

pub enum Condition<DB: crate::OrmDatabase> {
    Compare(Field, Operator, BindValue<DB>),
    ColumnCompare(Field, Operator, Field),
    In(Field, Vec<BindValue<DB>>, bool),
    IsNull(Field, bool, PhantomData<fn() -> DB>),
    JsonLookup(
        Field,
        &'static [&'static str],
        JsonOperator,
        serde_json::Value,
        PhantomData<fn() -> DB>,
    ),
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
}

impl<DB: crate::OrmDatabase> Clone for Condition<DB> {
    fn clone(&self) -> Self {
        match self {
            Self::Compare(field, operator, value) => {
                Self::Compare(*field, *operator, value.clone())
            }
            Self::ColumnCompare(left, operator, right) => {
                Self::ColumnCompare(*left, *operator, *right)
            }
            Self::In(field, values, negated) => Self::In(*field, values.clone(), *negated),
            Self::IsNull(field, value, _) => Self::IsNull(*field, *value, PhantomData),
            Self::JsonLookup(field, path, operator, value, _) => {
                Self::JsonLookup(*field, path, *operator, value.clone(), PhantomData)
            }
            Self::And(left, right) => Self::And(left.clone(), right.clone()),
            Self::Or(left, right) => Self::Or(left.clone(), right.clone()),
        }
    }
}

impl<DB: crate::OrmDatabase> Condition<DB>
where
    DB::SqlxArguments: Arguments<Database = DB>,
{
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
        value: serde_json::Value,
    ) -> Self {
        Self::JsonLookup(field, path, operator, value, PhantomData)
    }

    pub(crate) fn render(
        &self,
        dialect: &dyn crate::Dialect,
        binds: &mut Vec<BindValue<DB>>,
    ) -> Result<String> {
        match self {
            Self::Compare(field, operator, value) => {
                let column = validate_qualified_identifier(dialect, field.name())?;
                binds.push(value.clone());
                let placeholder = binds
                    .last()
                    .expect("value was just pushed")
                    .placeholder(dialect, binds.len());
                if *operator == Operator::ILike {
                    Ok(format!("LOWER({column}) LIKE LOWER({placeholder})"))
                } else {
                    Ok(format!("{column} {} {}", operator.sql(), placeholder))
                }
            }
            Self::IsNull(field, is_null, _) => Ok(format!(
                "{} IS {}NULL",
                validate_qualified_identifier(dialect, field.name())?,
                if *is_null { "" } else { "NOT " }
            )),
            Self::In(field, values, negated) => {
                let column = validate_qualified_identifier(dialect, field.name())?;
                if values.is_empty() {
                    return Ok(if *negated { "1=1" } else { "1=0" }.to_owned());
                }
                let placeholders = values
                    .iter()
                    .map(|value| {
                        binds.push(value.clone());
                        Ok(binds
                            .last()
                            .expect("value was just pushed")
                            .placeholder(dialect, binds.len()))
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok(format!(
                    "{column} {}IN ({})",
                    if *negated { "NOT " } else { "" },
                    placeholders.join(", ")
                ))
            }
            Self::JsonLookup(field, path, operator, value, _) => crate::query::render_json_lookup(
                dialect,
                field.name(),
                path,
                *operator,
                value,
                binds,
            ),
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
            Self::ColumnCompare(left, operator, right) => Ok(format!(
                "{} {} {}",
                validate_qualified_identifier(dialect, left.name())?,
                operator.sql(),
                validate_qualified_identifier(dialect, right.name())?
            )),
        }
    }
}

pub(crate) fn validate_identifier(dialect: &dyn crate::Dialect, name: &str) -> Result<String> {
    dialect
        .quote_identifier(name)
        .map_err(|_| Error::InvalidIdentifier(name.to_owned()))
}

pub(crate) fn validate_qualified_identifier(
    dialect: &dyn crate::Dialect,
    name: &str,
) -> Result<String> {
    name.split('.')
        .map(|part| validate_identifier(dialect, part))
        .collect::<Result<Vec<_>>>()
        .map(|parts| parts.join("."))
}
