use crate::{
    BindValue, Condition, DefaultDatabase, Dialect, Error, Field, JsonOperator, ModelField,
    OrderBy, OrmDatabase, Result, SortDirection,
    field::{validate_identifier, validate_qualified_identifier},
};

#[derive(Clone)]
pub struct Statement<DB: OrmDatabase = DefaultDatabase> {
    pub sql: String,
    pub binds: Vec<BindValue<DB>>,
    pub(crate) marker: std::marker::PhantomData<fn() -> DB>,
}

impl<DB: OrmDatabase> std::fmt::Debug for Statement<DB> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Statement")
            .field("sql", &self.sql)
            .field("bind_count", &self.binds.len())
            .finish()
    }
}

impl<DB: OrmDatabase> Default for Statement<DB> {
    fn default() -> Self {
        Self {
            sql: String::new(),
            binds: Vec::new(),
            marker: std::marker::PhantomData,
        }
    }
}

impl<DB: OrmDatabase> Statement<DB> {
    pub fn from_sql(dialect: &DB::Dialect, sql: &str, binds: Vec<BindValue<DB>>) -> Result<Self> {
        let sql = rewrite_placeholders(dialect, sql, &binds)?;
        Ok(Self {
            sql,
            binds,
            marker: std::marker::PhantomData,
        })
    }
}

pub struct InsertBuilder<'a, DB: OrmDatabase> {
    dialect: &'a dyn Dialect,
    table: String,
    values: Vec<(String, InsertValue<DB>)>,
    returning: Option<String>,
}

enum InsertValue<DB: OrmDatabase> {
    Bound(BindValue<DB>),
    CurrentTimestamp,
}

impl<'a, DB: OrmDatabase> InsertBuilder<'a, DB>
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB>,
{
    pub fn into(dialect: &'a dyn Dialect, table: &str) -> Self {
        Self {
            dialect,
            table: table.to_owned(),
            values: Vec::new(),
            returning: None,
        }
    }

    pub fn value<V>(mut self, column: &'static str, value: V) -> Self
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        self.values
            .push((column.to_owned(), InsertValue::Bound(BindValue::new(value))));
        self
    }

    pub fn value_field<T>(self, field: ModelField<T>, value: T) -> Self
    where
        T: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        self.value(field.name(), value)
    }

    pub fn current_timestamp(mut self, column: &'static str) -> Self {
        self.values
            .push((column.to_owned(), InsertValue::CurrentTimestamp));
        self
    }

    pub fn current_timestamp_field<T>(self, field: ModelField<T>) -> Self {
        self.current_timestamp(field.name())
    }

    pub fn returning(mut self, column: &str) -> Self {
        self.returning = Some(column.to_owned());
        self
    }

    pub fn returning_field<T>(self, field: ModelField<T>) -> Self {
        self.returning(field.name())
    }

    pub fn build(self) -> Result<Statement<DB>> {
        if self.values.is_empty() {
            return Err(Error::Query(
                "insert requires at least one value".to_owned(),
            ));
        }
        let table = validate_identifier(self.dialect, &self.table)?;
        let columns = self
            .values
            .iter()
            .map(|(column, _)| validate_identifier(self.dialect, column))
            .collect::<Result<Vec<_>>>()?;
        let mut binds = Vec::new();
        let expressions = self
            .values
            .iter()
            .map(|(_, value)| match value {
                InsertValue::Bound(value) => {
                    binds.push(value.clone());
                    Ok(binds
                        .last()
                        .expect("value was just pushed")
                        .placeholder(self.dialect, binds.len()))
                }
                InsertValue::CurrentTimestamp => Ok(self
                    .dialect
                    .current_value(crate::FieldType::TimestampTz)
                    .to_owned()),
            })
            .collect::<Result<Vec<_>>>()?;
        let mut sql = format!(
            "INSERT INTO {table} ({}) VALUES ({})",
            columns.join(", "),
            expressions.join(", ")
        );
        if let Some(returning) = self.returning {
            sql.push_str(" RETURNING ");
            sql.push_str(&validate_identifier(self.dialect, &returning)?);
        }
        Ok(Statement {
            sql,
            binds,
            marker: std::marker::PhantomData,
        })
    }
}

enum UpdateValue<DB: OrmDatabase> {
    Bound(BindValue<DB>),
    CurrentTimestamp,
}

pub struct UpdateBuilder<'a, DB: OrmDatabase> {
    dialect: &'a dyn Dialect,
    table: String,
    values: Vec<(String, UpdateValue<DB>)>,
    conditions: Vec<Condition<DB>>,
}

impl<'a, DB: OrmDatabase> UpdateBuilder<'a, DB>
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB>,
{
    pub fn table(dialect: &'a dyn Dialect, table: &str) -> Self {
        Self {
            dialect,
            table: table.to_owned(),
            values: Vec::new(),
            conditions: Vec::new(),
        }
    }

    pub fn set<V>(mut self, column: &'static str, value: V) -> Self
    where
        V: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        self.values
            .push((column.to_owned(), UpdateValue::Bound(BindValue::new(value))));
        self
    }

    pub fn set_field<T>(self, field: ModelField<T>, value: T) -> Self
    where
        T: Clone + Send + Sync + 'static + sqlx::Type<DB> + for<'q> sqlx::Encode<'q, DB>,
    {
        self.set(field.name(), value)
    }

    pub fn set_current_timestamp(mut self, column: &'static str) -> Self {
        self.values
            .push((column.to_owned(), UpdateValue::CurrentTimestamp));
        self
    }

    pub fn set_current_timestamp_field<T>(self, field: ModelField<T>) -> Self {
        self.set_current_timestamp(field.name())
    }

    pub fn filter(mut self, condition: Condition<DB>) -> Self {
        self.conditions.push(condition);
        self
    }

    pub fn build(self) -> Result<Statement<DB>> {
        if self.values.is_empty() {
            return Err(Error::Query(
                "update requires at least one value".to_owned(),
            ));
        }
        if self.conditions.is_empty() {
            return Err(Error::Query(
                "update requires at least one condition".to_owned(),
            ));
        }
        let table = validate_identifier(self.dialect, &self.table)?;
        let mut binds = Vec::new();
        let mut assignments = Vec::with_capacity(self.values.len());
        for (column, value) in self.values {
            let column = validate_identifier(self.dialect, &column)?;
            let expression = match value {
                UpdateValue::Bound(value) => {
                    binds.push(value);
                    binds
                        .last()
                        .expect("value was just pushed")
                        .placeholder(self.dialect, binds.len())
                }
                UpdateValue::CurrentTimestamp => self
                    .dialect
                    .current_value(crate::FieldType::TimestampTz)
                    .to_owned(),
            };
            assignments.push(format!("{column} = {expression}"));
        }
        let conditions = self
            .conditions
            .iter()
            .map(|condition| condition.render(self.dialect, &mut binds))
            .collect::<Result<Vec<_>>>()?;
        Ok(Statement {
            sql: format!(
                "UPDATE {table} SET {} WHERE {}",
                assignments.join(", "),
                conditions.join(" AND ")
            ),
            binds,
            marker: std::marker::PhantomData,
        })
    }
}

pub struct DeleteBuilder<'a, DB: OrmDatabase> {
    dialect: &'a dyn Dialect,
    table: String,
    conditions: Vec<Condition<DB>>,
}

impl<'a, DB: OrmDatabase> DeleteBuilder<'a, DB>
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB>,
{
    pub fn from(dialect: &'a dyn Dialect, table: &str) -> Self {
        Self {
            dialect,
            table: table.to_owned(),
            conditions: Vec::new(),
        }
    }

    pub fn filter(mut self, condition: Condition<DB>) -> Self {
        self.conditions.push(condition);
        self
    }

    pub fn build(self) -> Result<Statement<DB>> {
        if self.conditions.is_empty() {
            return Err(Error::Query(
                "delete requires at least one condition".to_owned(),
            ));
        }
        let table = validate_identifier(self.dialect, &self.table)?;
        let mut binds = Vec::new();
        let conditions = self
            .conditions
            .iter()
            .map(|condition| condition.render(self.dialect, &mut binds))
            .collect::<Result<Vec<_>>>()?;
        Ok(Statement {
            sql: format!("DELETE FROM {table} WHERE {}", conditions.join(" AND ")),
            binds,
            marker: std::marker::PhantomData,
        })
    }
}

fn rewrite_placeholders<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    sql: &str,
    binds: &[BindValue<DB>],
) -> Result<String> {
    let bind_count = binds.len();
    if dialect.name() == "sqlite" {
        let count = count_placeholders(sql)?;
        if count != bind_count {
            return Err(Error::Query(format!(
                "query has {count} placeholders but {bind_count} values were bound"
            )));
        }
        return Ok(sql.to_owned());
    }

    let bytes = sql.as_bytes();
    let mut output = String::with_capacity(sql.len() + bind_count);
    let mut index = 0;
    let mut bind_index = 0;
    let mut state = SqlLexState::Normal;
    while index < bytes.len() {
        if matches!(&state, SqlLexState::Normal)
            && let Some((end, delimiter)) = dollar_quote_delimiter(bytes, index)
        {
            output.push_str(&sql[index..end]);
            state = SqlLexState::DollarQuoted(delimiter);
            index = end;
            continue;
        }
        let byte = bytes[index];
        match &state {
            SqlLexState::Normal => match byte {
                b'\'' => {
                    output.push('\'');
                    state = SqlLexState::SingleQuoted;
                    index += 1;
                }
                b'"' => {
                    output.push('"');
                    state = SqlLexState::DoubleQuoted;
                    index += 1;
                }
                b'`' => {
                    output.push('`');
                    state = SqlLexState::BacktickQuoted;
                    index += 1;
                }
                b'-' if bytes.get(index + 1) == Some(&b'-') => {
                    output.push_str("--");
                    state = SqlLexState::LineComment;
                    index += 2;
                }
                b'/' if bytes.get(index + 1) == Some(&b'*') => {
                    output.push_str("/*");
                    state = SqlLexState::BlockComment;
                    index += 2;
                }
                b'?' if dialect.name() == "postgres" && is_postgres_json_operator(bytes, index) => {
                    output.push('?');
                    index += 1;
                }
                b'?' => {
                    bind_index += 1;
                    if bind_index > bind_count {
                        return Err(Error::Query(
                            "query has more placeholders than bound values".to_owned(),
                        ));
                    }
                    let bind = &binds[bind_index - 1];
                    let placeholder = if sql[index + 1..].trim_start().starts_with("::") {
                        dialect.placeholder(bind_index)
                    } else {
                        bind.placeholder(dialect, bind_index)
                    };
                    output.push_str(&placeholder);
                    index += 1;
                }
                _ => copy_char(sql, &mut index, &mut output),
            },
            SqlLexState::SingleQuoted => {
                if byte == b'\'' {
                    output.push('\'');
                    index += 1;
                    if bytes.get(index) == Some(&b'\'') {
                        output.push('\'');
                        index += 1;
                    } else {
                        state = SqlLexState::Normal;
                    }
                } else {
                    copy_char(sql, &mut index, &mut output);
                }
            }
            SqlLexState::DoubleQuoted => {
                if byte == b'"' {
                    output.push('"');
                    index += 1;
                    if bytes.get(index) == Some(&b'"') {
                        output.push('"');
                        index += 1;
                    } else {
                        state = SqlLexState::Normal;
                    }
                } else {
                    copy_char(sql, &mut index, &mut output);
                }
            }
            SqlLexState::BacktickQuoted => {
                if byte == b'`' {
                    output.push('`');
                    index += 1;
                    state = SqlLexState::Normal;
                } else {
                    copy_char(sql, &mut index, &mut output);
                }
            }
            SqlLexState::LineComment => {
                if byte == b'\n' {
                    output.push('\n');
                    index += 1;
                    state = SqlLexState::Normal;
                } else {
                    copy_char(sql, &mut index, &mut output);
                }
            }
            SqlLexState::BlockComment => {
                if byte == b'*' && bytes.get(index + 1) == Some(&b'/') {
                    output.push_str("*/");
                    index += 2;
                    state = SqlLexState::Normal;
                } else {
                    copy_char(sql, &mut index, &mut output);
                }
            }
            SqlLexState::DollarQuoted(delimiter) if bytes[index..].starts_with(delimiter) => {
                output.push_str(&sql[index..index + delimiter.len()]);
                index += delimiter.len();
                state = SqlLexState::Normal;
                continue;
            }
            SqlLexState::DollarQuoted(_) => copy_char(sql, &mut index, &mut output),
        }
    }
    if bind_index != bind_count {
        return Err(Error::Query(format!(
            "query has {bind_index} placeholders but {bind_count} values were bound"
        )));
    }
    Ok(output)
}

fn is_postgres_json_operator(bytes: &[u8], index: usize) -> bool {
    if matches!(bytes.get(index + 1), Some(b'|') | Some(b'&')) {
        return true;
    }

    let previous = bytes[..index]
        .iter()
        .rev()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace());
    let next = bytes[index + 1..]
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace());
    matches!(
        (previous, next),
        (
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'"' | b'\'' | b')' | b']'),
            Some(b'\''),
        )
    )
}

fn copy_char(sql: &str, index: &mut usize, output: &mut String) {
    let character = sql[*index..]
        .chars()
        .next()
        .expect("index is within the SQL string");
    output.push(character);
    *index += character.len_utf8();
}

fn count_placeholders(sql: &str) -> Result<usize> {
    let mut count = 0;
    let mut state = SqlLexState::Normal;
    let bytes = sql.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if matches!(&state, SqlLexState::Normal)
            && let Some((end, delimiter)) = dollar_quote_delimiter(bytes, index)
        {
            state = SqlLexState::DollarQuoted(delimiter);
            index = end;
            continue;
        }
        let byte = bytes[index];
        match &state {
            SqlLexState::Normal => match byte {
                b'\'' => state = SqlLexState::SingleQuoted,
                b'"' => state = SqlLexState::DoubleQuoted,
                b'`' => state = SqlLexState::BacktickQuoted,
                b'-' if bytes.get(index + 1) == Some(&b'-') => {
                    state = SqlLexState::LineComment;
                    index += 1;
                }
                b'/' if bytes.get(index + 1) == Some(&b'*') => {
                    state = SqlLexState::BlockComment;
                    index += 1;
                }
                b'?' => count += 1,
                _ => {}
            },
            SqlLexState::SingleQuoted if byte == b'\'' => {
                if bytes.get(index + 1) == Some(&b'\'') {
                    index += 1;
                } else {
                    state = SqlLexState::Normal;
                }
            }
            SqlLexState::DoubleQuoted if byte == b'"' => state = SqlLexState::Normal,
            SqlLexState::BacktickQuoted if byte == b'`' => state = SqlLexState::Normal,
            SqlLexState::LineComment if byte == b'\n' => state = SqlLexState::Normal,
            SqlLexState::BlockComment if byte == b'*' && bytes.get(index + 1) == Some(&b'/') => {
                state = SqlLexState::Normal;
                index += 1;
            }
            SqlLexState::DollarQuoted(delimiter) if bytes[index..].starts_with(delimiter) => {
                index += delimiter.len();
                state = SqlLexState::Normal;
                continue;
            }
            SqlLexState::DollarQuoted(_) => {}
            _ => {}
        }
        index += 1;
    }
    Ok(count)
}

fn dollar_quote_delimiter(bytes: &[u8], index: usize) -> Option<(usize, Vec<u8>)> {
    if bytes.get(index) != Some(&b'$') {
        return None;
    }
    let end = bytes[index + 1..].iter().position(|byte| *byte == b'$')? + index + 1;
    let tag = &bytes[index + 1..end];
    if !tag.is_empty()
        && (!tag[0].is_ascii_alphabetic() && tag[0] != b'_'
            || !tag[1..]
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_'))
    {
        return None;
    }
    let delimiter = bytes[index..=end].to_vec();
    Some((end + 1, delimiter))
}

#[derive(Clone)]
enum SqlLexState {
    Normal,
    SingleQuoted,
    DoubleQuoted,
    BacktickQuoted,
    LineComment,
    BlockComment,
    DollarQuoted(Vec<u8>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct QueryResult {
    pub rows_affected: u64,
    pub last_insert_id: Option<i64>,
}

pub(crate) fn render_sqlite_json_lookup<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    column: &str,
    path: &[&str],
    operator: JsonOperator,
    value: &serde_json::Value,
    binds: &mut Vec<BindValue<DB>>,
) -> Result<String>
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB>,
{
    let column = dialect.quote_identifier(column)?;
    if matches!(
        operator,
        JsonOperator::Eq | JsonOperator::Ne | JsonOperator::Contains
    ) {
        let json = json_lookup_value(value, operator)?;
        return sqlite_json_tree_predicate(
            dialect,
            &column,
            path,
            json,
            operator != JsonOperator::Contains,
            operator == JsonOperator::Ne,
            binds,
        );
    }

    match operator {
        JsonOperator::HasKey | JsonOperator::HasAnyKeys | JsonOperator::HasAllKeys => {
            if operator == JsonOperator::HasKey {
                let serde_json::Value::String(_) = value else {
                    return Err(invalid_json_lookup_value(operator));
                };
                let type_path = bind_json_path(dialect, path, binds)?;
                let each_path = bind_json_path(dialect, path, binds)?;
                let key_placeholder =
                    bind_string(dialect, binds, value.as_str().unwrap().to_owned());
                return Ok(format!(
                    "json_type({column}, {type_path}) = 'object' AND EXISTS (SELECT 1 FROM json_each({column}, {each_path}) AS json_entry WHERE json_entry.key = {key_placeholder})"
                ));
            }
            let serde_json::Value::Array(keys) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            if !keys.iter().all(serde_json::Value::is_string) {
                return Err(invalid_json_lookup_value(operator));
            }
            let type_path = bind_json_path(dialect, path, binds)?;
            let keys_json = serde_json::to_string(value)
                .map_err(|error| Error::Query(format!("could not serialize JSON keys: {error}")))?;
            if operator == JsonOperator::HasAnyKeys {
                let each_path = bind_json_path(dialect, path, binds)?;
                let keys_placeholder = bind_string(dialect, binds, keys_json);
                Ok(format!(
                    "json_type({column}, {type_path}) = 'object' AND EXISTS (SELECT 1 FROM json_each({column}, {each_path}) AS json_entry JOIN json_each({keys_placeholder}) AS json_key ON json_entry.key = json_key.value)"
                ))
            } else {
                let keys_placeholder = bind_string(dialect, binds, keys_json);
                let each_path = bind_json_path(dialect, path, binds)?;
                Ok(format!(
                    "json_type({column}, {type_path}) = 'object' AND NOT EXISTS (SELECT 1 FROM json_each({keys_placeholder}) AS json_key WHERE NOT EXISTS (SELECT 1 FROM json_each({column}, {each_path}) AS json_entry WHERE json_entry.key = json_key.value))"
                ))
            }
        }
        JsonOperator::Gt | JsonOperator::Gte | JsonOperator::Lt | JsonOperator::Lte => {
            let serde_json::Value::Number(_) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            let type_path = bind_json_path(dialect, path, binds)?;
            let value_path = bind_json_path(dialect, path, binds)?;
            let value_json =
                serde_json::to_string(json_lookup_value(value, operator)?).map_err(|error| {
                    Error::Query(format!("could not serialize JSON number: {error}"))
                })?;
            let number_placeholder = bind_string(dialect, binds, value_json);
            let operator_sql = json_operator_sql(operator)?;
            Ok(format!(
                "json_type({column}, {type_path}) IN ('integer', 'real') AND json_extract({column}, {value_path}) {operator_sql} json_extract({number_placeholder}, '$')"
            ))
        }
        JsonOperator::Like
        | JsonOperator::StartsWith
        | JsonOperator::EndsWith
        | JsonOperator::StringContains => {
            let serde_json::Value::String(input) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            let type_path = bind_json_path(dialect, path, binds)?;
            let value_path = bind_json_path(dialect, path, binds)?;
            let expression = format!("json_extract({column}, {value_path})");
            let second_expression = if operator == JsonOperator::EndsWith {
                let second_path = bind_json_path(dialect, path, binds)?;
                format!("json_extract({column}, {second_path})")
            } else {
                expression.clone()
            };
            let predicate = match operator {
                JsonOperator::Like => {
                    let placeholder = bind_string(dialect, binds, input.clone());
                    format!("{expression} LIKE {placeholder} ESCAPE '\\'")
                }
                JsonOperator::StartsWith => {
                    let length_placeholder = bind_string(dialect, binds, input.clone());
                    let value_placeholder = bind_string(dialect, binds, input.clone());
                    format!(
                        "substr({expression}, 1, length({length_placeholder})) = {value_placeholder}"
                    )
                }
                JsonOperator::EndsWith => {
                    let length_placeholder = bind_string(dialect, binds, input.clone());
                    let value_placeholder = bind_string(dialect, binds, input.clone());
                    format!(
                        "substr({expression}, length({second_expression}) - length({length_placeholder}) + 1) = {value_placeholder}"
                    )
                }
                JsonOperator::StringContains => {
                    let placeholder = bind_string(dialect, binds, input.clone());
                    format!("instr({expression}, {placeholder}) > 0")
                }
                _ => unreachable!(),
            };
            Ok(format!(
                "json_type({column}, {type_path}) = 'text' AND {predicate}"
            ))
        }
        JsonOperator::Eq | JsonOperator::Ne | JsonOperator::Contains => {
            unreachable!("handled above")
        }
    }
}

pub(crate) fn render_postgres_json_lookup<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    column: &str,
    path: &[&str],
    operator: JsonOperator,
    value: &serde_json::Value,
    binds: &mut Vec<BindValue<DB>>,
) -> Result<String>
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB>,
{
    let column = dialect.quote_identifier(column)?;
    let mut path_placeholders = Vec::with_capacity(path.len());
    for segment in path {
        path_placeholders.push(bind_string(dialect, binds, (*segment).to_owned()));
    }
    let expression = if path_placeholders.is_empty() {
        format!("{column}::JSONB")
    } else {
        format!(
            "jsonb_extract_path({column}::JSONB, {})",
            path_placeholders.join(", ")
        )
    };

    let operator_sql = match operator {
        JsonOperator::Eq | JsonOperator::Ne | JsonOperator::Contains => {
            let placeholder = bind_json(dialect, binds, value.clone());
            let sql_operator = match operator {
                JsonOperator::Eq => "=",
                JsonOperator::Ne => "<>",
                JsonOperator::Contains => "@>",
                _ => unreachable!(),
            };
            if operator == JsonOperator::Contains {
                format!("{expression} @> {placeholder}")
            } else {
                format!("{expression} {sql_operator} {placeholder}")
            }
        }
        JsonOperator::HasKey => {
            let serde_json::Value::String(_) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            let placeholder = bind_string(dialect, binds, value.as_str().unwrap().to_owned());
            format!(
                "jsonb_typeof({expression}) = 'object' AND jsonb_exists({expression}, {placeholder})"
            )
        }
        JsonOperator::HasAnyKeys | JsonOperator::HasAllKeys => {
            let serde_json::Value::Array(keys) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            if !keys.iter().all(serde_json::Value::is_string) {
                return Err(invalid_json_lookup_value(operator));
            }
            let placeholder = bind_json(dialect, binds, value.clone());
            if operator == JsonOperator::HasAnyKeys {
                format!(
                    "jsonb_typeof({expression}) = 'object' AND jsonb_exists_any({expression}, ARRAY(SELECT jsonb_array_elements_text({placeholder})))"
                )
            } else {
                format!(
                    "jsonb_typeof({expression}) = 'object' AND NOT EXISTS (SELECT 1 FROM jsonb_array_elements_text({placeholder}) AS json_key(value) WHERE NOT jsonb_exists({expression}, json_key.value))"
                )
            }
        }
        JsonOperator::Gt | JsonOperator::Gte | JsonOperator::Lt | JsonOperator::Lte => {
            let serde_json::Value::Number(_) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            let placeholder = bind_json(dialect, binds, value.clone());
            format!(
                "jsonb_typeof({expression}) = 'number' AND {expression} {} {placeholder}",
                json_operator_sql(operator)?
            )
        }
        JsonOperator::Like
        | JsonOperator::StartsWith
        | JsonOperator::EndsWith
        | JsonOperator::StringContains => {
            let serde_json::Value::String(input) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            let text_expression = format!("({expression} #>> '{{}}')");
            let placeholder = bind_string(dialect, binds, input.clone());
            let predicate = match operator {
                JsonOperator::Like => {
                    format!("{text_expression} LIKE {placeholder} ESCAPE '\\'")
                }
                JsonOperator::StartsWith => {
                    format!("left({text_expression}, char_length({placeholder})) = {placeholder}")
                }
                JsonOperator::EndsWith => {
                    format!("right({text_expression}, char_length({placeholder})) = {placeholder}")
                }
                JsonOperator::StringContains => {
                    format!("strpos({text_expression}, {placeholder}) > 0")
                }
                _ => unreachable!(),
            };
            format!("jsonb_typeof({expression}) = 'string' AND {predicate}")
        }
    };
    Ok(operator_sql)
}

pub(crate) fn render_json_lookup<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    column: &str,
    path: &[&str],
    operator: JsonOperator,
    value: &serde_json::Value,
    binds: &mut Vec<BindValue<DB>>,
) -> Result<String>
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB>,
{
    match dialect.name() {
        "sqlite" => render_sqlite_json_lookup(dialect, column, path, operator, value, binds),
        "postgres" => render_postgres_json_lookup(dialect, column, path, operator, value, binds),
        driver => Err(Error::Query(format!(
            "JSON path queries are not supported by the `{driver}` dialect"
        ))),
    }
}

fn sqlite_json_tree_predicate<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    column: &str,
    path: &[&str],
    candidate: &serde_json::Value,
    exact: bool,
    negate: bool,
    binds: &mut Vec<BindValue<DB>>,
) -> Result<String>
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB>,
{
    let type_path = if negate {
        Some(bind_json_path(dialect, path, binds)?)
    } else {
        None
    };
    let path_placeholder = bind_json_path(dialect, path, binds)?;
    let candidate = serde_json::to_string(candidate)
        .map_err(|error| Error::Query(format!("could not serialize JSON lookup value: {error}")))?;
    let candidate_placeholder = bind_string(dialect, binds, candidate);
    let relation = if exact {
        "expected_child.key = source_child.key"
    } else {
        "(expected_parent.type = 'object' AND expected_child.key = source_child.key OR expected_parent.type = 'array')"
    };
    let equal_children = if exact {
        "AND NOT EXISTS (
            SELECT 1
            FROM json_expected AS expected_parent
            JOIN json_source AS source_parent ON source_parent.id = (
                SELECT source_id FROM json_match WHERE expected_id = expected_parent.id LIMIT 1
            )
            WHERE expected_parent.type IN ('object', 'array')
              AND (SELECT COUNT(*) FROM json_expected AS child WHERE child.parent = expected_parent.id)
                  <> (SELECT COUNT(*) FROM json_source AS child WHERE child.parent = source_parent.id)
        )"
    } else {
        ""
    };
    let root_comparison = sqlite_node_comparison("expected_node", "source_node");
    let child_comparison = sqlite_node_comparison("expected_child", "source_child");
    let exists = format!(
        "EXISTS (
            WITH RECURSIVE
            json_source(id, parent, key, type, value) AS (
                SELECT id, parent, key, type, value
                FROM json_tree({column}, {path_placeholder})
            ),
            json_expected(id, parent, key, type, value) AS (
                SELECT id, parent, key, type, value
                FROM json_tree({candidate_placeholder})
            ),
            json_match(expected_id, source_id) AS (
                SELECT expected_node.id, source_node.id
                FROM json_expected AS expected_node
                JOIN json_source AS source_node
                  ON expected_node.parent IS NULL
                 AND source_node.parent IS NULL
                 AND {root_comparison}
                UNION
                SELECT expected_child.id, source_child.id
                FROM json_match AS matched
                JOIN json_expected AS expected_parent ON expected_parent.id = matched.expected_id
                JOIN json_source AS source_parent ON source_parent.id = matched.source_id
                JOIN json_expected AS expected_child ON expected_child.parent = expected_parent.id
                JOIN json_source AS source_child ON source_child.parent = source_parent.id
                WHERE {relation}
                  AND {child_comparison}
            )
            SELECT 1
            WHERE NOT EXISTS (
                SELECT 1
                FROM json_expected AS expected_node
                WHERE NOT EXISTS (
                    SELECT 1 FROM json_match AS matched
                    WHERE matched.expected_id = expected_node.id
                )
            )
            {equal_children}
            LIMIT 1
        )"
    );
    if negate {
        Ok(format!(
            "json_type({column}, {}) IS NOT NULL AND NOT {exists}",
            type_path.expect("negated query path is bound")
        ))
    } else {
        Ok(exists)
    }
}

fn sqlite_node_comparison(expected: &str, source: &str) -> String {
    format!(
        "({expected}.type = {source}.type
         OR ({expected}.type IN ('integer', 'real') AND {source}.type IN ('integer', 'real')))
        AND (
            {expected}.type IN ('object', 'array')
            OR ({expected}.type IN ('integer', 'real') AND {expected}.value = {source}.value)
            OR ({expected}.type NOT IN ('object', 'array', 'integer', 'real')
                AND {expected}.value IS {source}.value)
        )"
    )
}

fn bind_json_path<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    path: &[&str],
    binds: &mut Vec<BindValue<DB>>,
) -> Result<String>
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB>,
{
    let json_path = if path.is_empty() {
        "$".to_owned()
    } else {
        format!("$.{}", path.join("."))
    };
    Ok(bind_string(dialect, binds, json_path))
}

fn bind_string<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    binds: &mut Vec<BindValue<DB>>,
    value: String,
) -> String
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB>,
{
    binds.push(DB::string_parameter(value));
    binds
        .last()
        .expect("value was just pushed")
        .placeholder(dialect, binds.len())
}

fn bind_json<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    binds: &mut Vec<BindValue<DB>>,
    value: serde_json::Value,
) -> String
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB>,
{
    binds.push(DB::json_parameter(value));
    binds
        .last()
        .expect("value was just pushed")
        .placeholder(dialect, binds.len())
}

fn json_lookup_value(value: &serde_json::Value, _: JsonOperator) -> Result<&serde_json::Value> {
    Ok(value)
}

fn invalid_json_lookup_value(operator: JsonOperator) -> Error {
    Error::Query(format!(
        "invalid value type for JSON lookup operation {operator:?}"
    ))
}

fn json_operator_sql(operator: JsonOperator) -> Result<&'static str> {
    match operator {
        JsonOperator::Gt => Ok(">"),
        JsonOperator::Gte => Ok(">="),
        JsonOperator::Lt => Ok("<"),
        JsonOperator::Lte => Ok("<="),
        _ => Err(Error::Query(format!(
            "operation {operator:?} is not a JSON comparison"
        ))),
    }
}

pub struct SelectBuilder<'a, DB: OrmDatabase = DefaultDatabase> {
    dialect: &'a dyn Dialect,
    table: String,
    columns: Vec<String>,
    default_columns: Vec<String>,
    count_all: bool,
    joins: Vec<JoinClause>,
    conditions: Vec<Condition<DB>>,
    marker: std::marker::PhantomData<fn() -> DB>,
    order: Vec<OrderClause>,
    limit: Option<u64>,
    offset: Option<u64>,
    for_update: bool,
}

#[derive(Clone, Copy)]
enum JoinKind {
    Inner,
    Left,
    Right,
}

struct JoinClause {
    kind: JoinKind,
    table: String,
    left: String,
    right: String,
}

enum OrderClause {
    Column(String, SortDirection),
    OneFirst(String),
}

impl<'a, DB: OrmDatabase> SelectBuilder<'a, DB>
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB>,
{
    pub fn from(dialect: &'a dyn Dialect, table: &str) -> Self {
        Self {
            dialect,
            table: table.to_owned(),
            columns: Vec::new(),
            default_columns: Vec::new(),
            count_all: false,
            joins: Vec::new(),
            conditions: Vec::new(),
            marker: std::marker::PhantomData,
            order: Vec::new(),
            limit: None,
            offset: None,
            for_update: false,
        }
    }

    pub fn select(mut self, column: Field) -> Self {
        self.columns.push(column.name().to_owned());
        self
    }

    pub fn select_count(mut self) -> Self {
        self.count_all = true;
        self
    }

    pub fn join(self, table: &str, left: &str, right: &str) -> Self {
        self.add_join(JoinKind::Inner, table, left, right)
    }

    pub fn left_join(self, table: &str, left: &str, right: &str) -> Self {
        self.add_join(JoinKind::Left, table, left, right)
    }

    pub fn right_join(self, table: &str, left: &str, right: &str) -> Self {
        self.add_join(JoinKind::Right, table, left, right)
    }

    fn add_join(mut self, kind: JoinKind, table: &str, left: &str, right: &str) -> Self {
        self.joins.push(JoinClause {
            kind,
            table: table.to_owned(),
            left: left.to_owned(),
            right: right.to_owned(),
        });
        self
    }

    pub(crate) fn with_model_fields(mut self, fields: &[crate::FieldInfo]) -> Self {
        self.default_columns = fields
            .iter()
            .map(|field| field.column_name.to_owned())
            .collect();
        self
    }

    pub fn filter(mut self, condition: Condition<DB>) -> Self {
        self.conditions.push(condition);
        self
    }

    pub fn order_by(mut self, order: OrderBy) -> Self {
        self.order.push(OrderClause::Column(
            order.field().name().to_owned(),
            order.direction(),
        ));
        self
    }

    pub fn order_by_name(mut self, column: &str, direction: SortDirection) -> Self {
        self.order
            .push(OrderClause::Column(column.to_owned(), direction));
        self
    }

    pub fn order_by_one_first(mut self, column: &str) -> Self {
        self.order.push(OrderClause::OneFirst(column.to_owned()));
        self
    }

    pub fn limit(mut self, limit: u64) -> Self {
        self.limit = Some(limit);
        self
    }

    pub fn offset(mut self, offset: u64) -> Self {
        self.offset = Some(offset);
        self
    }

    pub fn for_update(mut self) -> Self {
        self.for_update = true;
        self
    }

    pub fn build(self) -> Result<Statement<DB>> {
        let table = validate_identifier(self.dialect, &self.table)?;
        if self.for_update && self.dialect.name() != "postgres" {
            return Err(Error::Query(
                "FOR UPDATE is not supported by this database dialect".to_owned(),
            ));
        }
        if self.count_all && !self.columns.is_empty() {
            return Err(Error::Query(
                "count selection cannot be combined with column selections".to_owned(),
            ));
        }
        let selected_columns: &[String] = if self.count_all {
            &[]
        } else if self.columns.is_empty() {
            &self.default_columns
        } else {
            &self.columns
        };
        let columns = if self.count_all {
            "COUNT(*)".to_owned()
        } else if selected_columns.is_empty() {
            "*".to_owned()
        } else {
            selected_columns
                .iter()
                .map(|column| {
                    let quoted = validate_select_identifier(self.dialect, column)?;
                    Ok(quoted)
                })
                .collect::<Result<Vec<_>>>()?
                .join(", ")
        };
        let mut statement = Statement {
            sql: format!("SELECT {columns} FROM {table}"),
            binds: Vec::new(),
            marker: std::marker::PhantomData,
        };
        for join in self.joins {
            let table = validate_qualified_identifier(self.dialect, &join.table)?;
            let left = validate_qualified_identifier(self.dialect, &join.left)?;
            let right = validate_qualified_identifier(self.dialect, &join.right)?;
            let kind = match join.kind {
                JoinKind::Inner => "INNER",
                JoinKind::Left => "LEFT",
                JoinKind::Right => "RIGHT",
            };
            statement
                .sql
                .push_str(&format!(" {kind} JOIN {table} ON {left} = {right}"));
        }
        if !self.conditions.is_empty() {
            let conditions = self
                .conditions
                .iter()
                .map(|condition| condition.render(self.dialect, &mut statement.binds))
                .collect::<Result<Vec<_>>>()?;
            statement.sql.push_str(" WHERE ");
            statement.sql.push_str(&conditions.join(" AND "));
        }
        if !self.order.is_empty() {
            let order = self
                .order
                .iter()
                .map(|clause| match clause {
                    OrderClause::Column(column, direction) => Ok(format!(
                        "{} {}",
                        validate_qualified_identifier(self.dialect, column)?,
                        match direction {
                            SortDirection::Asc => "ASC",
                            SortDirection::Desc => "DESC",
                        }
                    )),
                    OrderClause::OneFirst(column) => Ok(format!(
                        "{} = 1 DESC",
                        validate_qualified_identifier(self.dialect, column)?
                    )),
                })
                .collect::<Result<Vec<_>>>()?;
            statement.sql.push_str(" ORDER BY ");
            statement.sql.push_str(&order.join(", "));
        }
        if let Some(limit) = self.limit {
            statement.sql.push_str(&format!(" LIMIT {limit}"));
        }
        if let Some(offset) = self.offset {
            statement.sql.push_str(&format!(" OFFSET {offset}"));
        }
        if self.for_update {
            statement.sql.push_str(" FOR UPDATE");
        }
        Ok(statement)
    }
}

fn validate_select_identifier(dialect: &dyn Dialect, identifier: &str) -> Result<String> {
    if identifier == "*" {
        return Ok("*".to_owned());
    }
    if let Some(table) = identifier.strip_suffix(".*") {
        return Ok(format!(
            "{}.*",
            validate_qualified_identifier(dialect, table)?
        ));
    }
    validate_qualified_identifier(dialect, identifier)
}

pub(crate) fn build_create_table<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    model: &crate::ModelInfo,
) -> Result<Statement<DB>> {
    let table = validate_identifier(dialect, model.table_name)?;
    let columns = model
        .fields
        .iter()
        .map(|field| build_column_definition(dialect, field))
        .collect::<Result<Vec<_>>>()?;
    Ok(Statement {
        sql: format!(
            "CREATE TABLE IF NOT EXISTS {table} ({})",
            columns.join(", ")
        ),
        binds: Vec::new(),
        marker: std::marker::PhantomData,
    })
}

pub(crate) fn build_create_index<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    index: &crate::IndexDefinition,
) -> Result<Statement<DB>> {
    if index.columns.is_empty() {
        return Err(Error::Query(format!(
            "index `{}` must contain at least one column",
            index.name
        )));
    }
    let columns = index
        .columns
        .iter()
        .map(|column| {
            let mut definition = validate_identifier(dialect, &column.name)?;
            if let Some(operator_class) = &column.operator_class {
                if dialect.name() != "postgres" {
                    return Err(Error::Query(
                        "index operator classes are only supported by PostgreSQL".to_owned(),
                    ));
                }
                definition.push(' ');
                definition.push_str(&validate_identifier(dialect, operator_class)?);
            }
            if column.descending {
                definition.push_str(" DESC");
            }
            Ok(definition)
        })
        .collect::<Result<Vec<_>>>()?;
    let predicates = index
        .predicates
        .iter()
        .map(|predicate| match predicate {
            crate::IndexPredicate::IsNull(column) => {
                Ok(format!("{} IS NULL", validate_identifier(dialect, column)?))
            }
            crate::IndexPredicate::IsNotNull(column) => Ok(format!(
                "{} IS NOT NULL",
                validate_identifier(dialect, column)?
            )),
            crate::IndexPredicate::IsTrue(column) => Ok(format!(
                "{} = {}",
                validate_identifier(dialect, column)?,
                dialect.boolean_default(true)
            )),
            crate::IndexPredicate::IsFalse(column) => Ok(format!(
                "{} = {}",
                validate_identifier(dialect, column)?,
                dialect.boolean_default(false)
            )),
        })
        .collect::<Result<Vec<_>>>()?;
    if dialect.name() == "mysql" && !predicates.is_empty() {
        return Err(Error::Query(
            "partial indexes are not supported by MySQL".to_owned(),
        ));
    }
    let unique = if index.unique { " UNIQUE" } else { "" };
    let mut sql = if dialect.name() == "mysql" {
        format!(
            "CREATE{unique} INDEX {} ON {} ({})",
            validate_identifier(dialect, &index.name)?,
            validate_identifier(dialect, &index.table_name)?,
            columns.join(", ")
        )
    } else {
        format!(
            "CREATE{unique} INDEX IF NOT EXISTS {} ON {} ({})",
            validate_identifier(dialect, &index.name)?,
            validate_identifier(dialect, &index.table_name)?,
            columns.join(", ")
        )
    };
    if !predicates.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&predicates.join(" AND "));
    }
    Ok(Statement {
        sql,
        binds: Vec::new(),
        marker: std::marker::PhantomData,
    })
}

pub(crate) fn build_column_definition(
    dialect: &dyn Dialect,
    field: &crate::FieldInfo,
) -> Result<String> {
    if dialect.name() == "mysql" && field.text && field.unique {
        return Err(Error::Query(
            "MySQL TEXT columns cannot use the inline UNIQUE constraint; use VARCHAR(length), a hash column, or a prefix index".to_owned(),
        ));
    }
    if dialect.name() == "mysql" && field.text && field.primary_key {
        return Err(Error::Query(
            "MySQL TEXT columns cannot be primary keys".to_owned(),
        ));
    }
    let name = validate_identifier(dialect, field.column_name)?;
    let mut definition = if field.auto_increment && field.primary_key {
        format!("{name} {}", dialect.auto_increment_primary_key())
    } else {
        format!("{name} {}", dialect.column_type_for_field(field)?)
    };
    if let Some(source) = field.generated_lowercase_of {
        definition.push_str(" GENERATED ALWAYS AS (lower(");
        definition.push_str(&validate_identifier(dialect, source)?);
        definition.push_str(")) STORED");
    }
    if field.primary_key && !field.auto_increment {
        definition.push_str(" PRIMARY KEY");
    }
    if field.unique {
        definition.push_str(" UNIQUE");
    }
    if field.auto_create || field.auto_update {
        definition.push_str(" DEFAULT (");
        definition.push_str(dialect.current_value(field.field_type));
        definition.push(')');
    } else if let Some(default) = field.default {
        definition.push_str(" DEFAULT ");
        match default {
            crate::FieldDefault::Bool(value) => {
                definition.push_str(dialect.boolean_default(value));
            }
            crate::FieldDefault::Integer(value) => {
                definition.push_str(&value.to_string());
            }
            crate::FieldDefault::String(value) => {
                definition.push('\'');
                definition.push_str(&value.replace('\'', "''"));
                definition.push('\'');
            }
            crate::FieldDefault::Json(value) => {
                definition.push('\'');
                definition.push_str(&value.replace('\'', "''"));
                definition.push('\'');
                if dialect.name() == "postgres" {
                    definition.push_str("::JSONB");
                }
            }
            crate::FieldDefault::Uuid => definition.push_str(dialect.uuid_default()),
        }
    }
    if !field.nullable && !field.primary_key {
        definition.push_str(" NOT NULL");
    }
    Ok(definition)
}

pub(crate) fn insert_statement<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    model: &crate::ModelInfo,
    values: &[(&'static str, BindValue<DB>)],
    primary_key_is_none: bool,
) -> Result<Statement<DB>> {
    let fields = model
        .fields
        .iter()
        .filter(|field| !(field.auto_increment && field.primary_key && primary_key_is_none))
        .filter(|field| field.generated_lowercase_of.is_none())
        .filter(|field| {
            field.auto_create || field.auto_update || field_value(field.rust_name, values).is_some()
        })
        .collect::<Vec<_>>();
    if fields.is_empty() {
        return Err(Error::Query(
            "insert requires at least one value".to_owned(),
        ));
    }
    let columns = fields
        .iter()
        .map(|field| validate_identifier(dialect, field.column_name))
        .collect::<Result<Vec<_>>>()?;
    let mut binds = Vec::new();
    let expressions = fields
        .iter()
        .map(|field| {
            if field.auto_create || field.auto_update {
                Ok(dialect.current_value(field.field_type).to_owned())
            } else {
                let value = field_value(field.rust_name, values)
                    .expect("non-generated insert fields have a value");
                binds.push(value.clone());
                Ok(binds
                    .last()
                    .expect("value was just pushed")
                    .placeholder(dialect, binds.len()))
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let mut sql = format!(
        "INSERT INTO {} ({}) VALUES ({})",
        validate_identifier(dialect, model.table_name)?,
        columns.join(", "),
        expressions.join(", ")
    );
    if let Some(primary_key) = model.primary_key
        && model
            .fields
            .iter()
            .any(|field| field.auto_increment && field.primary_key)
        && dialect.name() != "mysql"
    {
        sql.push_str(&format!(
            " RETURNING {}",
            validate_identifier(dialect, primary_key)?
        ));
    }
    Ok(Statement {
        sql,
        binds,
        marker: std::marker::PhantomData,
    })
}

pub(crate) fn update_statement<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    model: &crate::ModelInfo,
    values: &[(&'static str, BindValue<DB>)],
    id: BindValue<DB>,
    expected_version: Option<i64>,
) -> Result<Statement<DB>> {
    let primary_key = model.primary_key.ok_or(Error::MissingPrimaryKey)?;
    let mut binds = Vec::new();
    let mut assignments = Vec::new();
    for field in model.fields {
        if field.primary_key
            || field.auto_increment
            || field.soft_delete
            || field.version
            || field.generated_lowercase_of.is_some()
        {
            continue;
        }
        if field.auto_update {
            assignments.push(format!(
                "{} = {}",
                validate_identifier(dialect, field.column_name)?,
                dialect.current_value(field.field_type)
            ));
            continue;
        }
        if field.auto_create {
            continue;
        }
        if let Some(value) = field_value(field.rust_name, values) {
            binds.push(value.clone());
            let placeholder = binds
                .last()
                .expect("value was just pushed")
                .placeholder(dialect, binds.len());
            assignments.push(format!(
                "{} = {}",
                validate_identifier(dialect, field.column_name)?,
                placeholder
            ));
        }
    }
    if let Some(version) = model.version_field {
        let field = model
            .fields
            .iter()
            .find(|field| field.column_name == version)
            .ok_or_else(|| Error::Query("version field metadata is invalid".to_owned()))?;
        assignments.push(format!(
            "{} = {} + 1",
            validate_identifier(dialect, field.column_name)?,
            validate_identifier(dialect, field.column_name)?
        ));
    }
    if assignments.is_empty() {
        return Err(Error::Query(
            "update requires at least one mutable field".to_owned(),
        ));
    }
    binds.push(id);
    let placeholder = binds
        .last()
        .expect("id was just pushed")
        .placeholder(dialect, binds.len());
    let mut where_clause = format!(
        "{} = {}",
        validate_identifier(dialect, primary_key)?,
        placeholder
    );
    if let (Some(version_column), Some(expected)) = (model.version_field, expected_version) {
        binds.push(DB::i64_parameter(expected));
        let placeholder = binds
            .last()
            .expect("version was just pushed")
            .placeholder(dialect, binds.len());
        where_clause.push_str(&format!(
            " AND {} = {}",
            validate_identifier(dialect, version_column)?,
            placeholder
        ));
    }
    if let Some(soft_delete) = model.soft_delete_field {
        where_clause.push_str(&format!(
            " AND {} IS NULL",
            validate_identifier(dialect, soft_delete)?
        ));
    }
    Ok(Statement {
        sql: format!(
            "UPDATE {} SET {} WHERE {where_clause}",
            validate_identifier(dialect, model.table_name)?,
            assignments.join(", ")
        ),
        binds,
        marker: std::marker::PhantomData,
    })
}

pub(crate) fn delete_statement<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    model: &crate::ModelInfo,
    id: BindValue<DB>,
    version: Option<i64>,
) -> Result<Statement<DB>> {
    delete_statement_with(dialect, model, id, None, version)
}

pub(crate) fn delete_statement_with<DB: OrmDatabase>(
    dialect: &dyn Dialect,
    model: &crate::ModelInfo,
    id: BindValue<DB>,
    soft_delete_value: Option<BindValue<DB>>,
    version: Option<i64>,
) -> Result<Statement<DB>> {
    let primary_key = model.primary_key.ok_or(Error::MissingPrimaryKey)?;
    if model.soft_delete_field.is_none() && soft_delete_value.is_some() {
        return Err(Error::Query(
            "delete_with requires a model with a soft-delete field".to_owned(),
        ));
    }
    let mut binds = Vec::new();
    let soft_delete_assignment = if let Some(soft_delete) = model.soft_delete_field {
        let soft_delete_field = model
            .fields
            .iter()
            .find(|field| field.column_name == soft_delete)
            .ok_or_else(|| Error::Query("soft-delete field metadata is invalid".to_owned()))?;
        let value = match soft_delete_value {
            Some(value) => {
                binds.push(value);
                binds
                    .last()
                    .expect("soft-delete value was just pushed")
                    .placeholder(dialect, binds.len())
            }
            None => dialect
                .current_value(soft_delete_field.field_type)
                .to_owned(),
        };
        Some((dialect.quote_identifier(soft_delete)?, value))
    } else {
        None
    };
    binds.push(id);
    let placeholder = binds
        .last()
        .expect("primary-key value was just pushed")
        .placeholder(dialect, binds.len());
    let mut where_clause = format!(
        "{} = {}",
        validate_identifier(dialect, primary_key)?,
        placeholder
    );
    if let Some(version_column) = model.version_field
        && let Some(expected) = version
    {
        binds.push(DB::i64_parameter(expected));
        let placeholder = binds
            .last()
            .expect("version was just pushed")
            .placeholder(dialect, binds.len());
        where_clause.push_str(&format!(
            " AND {} = {}",
            validate_identifier(dialect, version_column)?,
            placeholder
        ));
    }
    let sql = if let Some((soft_delete, value)) = soft_delete_assignment {
        let version_assignment = model
            .version_field
            .map(|column| {
                let column = validate_identifier(dialect, column)?;
                Ok::<_, Error>(format!(", {column} = {column} + 1"))
            })
            .transpose()?
            .unwrap_or_default();
        format!(
            "UPDATE {} SET {soft_delete} = {value}{version_assignment} WHERE {where_clause} AND {soft_delete} IS NULL",
            validate_identifier(dialect, model.table_name)?,
        )
    } else {
        format!(
            "DELETE FROM {} WHERE {where_clause}",
            validate_identifier(dialect, model.table_name)?
        )
    };
    Ok(Statement {
        sql,
        binds,
        marker: std::marker::PhantomData,
    })
}

fn field_value<'a, DB: OrmDatabase>(
    name: &str,
    values: &'a [(&'static str, BindValue<DB>)],
) -> Option<&'a BindValue<DB>> {
    values
        .iter()
        .find_map(|(field, value)| (*field == name).then_some(value))
}
