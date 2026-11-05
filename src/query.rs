use crate::{
    Condition, Dialect, Error, JsonOperator, OrderBy, Result, SortDirection, Value,
    field::validate_identifier,
};

#[derive(Clone, Debug, Default)]
pub struct Statement {
    pub sql: String,
    pub binds: Vec<Value>,
}

impl Statement {
    pub fn from_sql(dialect: &dyn Dialect, sql: &str, binds: Vec<Value>) -> Result<Self> {
        let sql = rewrite_placeholders(dialect, sql, &binds)?;
        Ok(Self { sql, binds })
    }
}

fn rewrite_placeholders(dialect: &dyn Dialect, sql: &str, binds: &[Value]) -> Result<String> {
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
        let byte = bytes[index];
        match state {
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
                    output.push_str(
                        &dialect.placeholder_for_value(bind_index, &binds[bind_index - 1])?,
                    );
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
        let byte = bytes[index];
        match state {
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
            _ => {}
        }
        index += 1;
    }
    Ok(count)
}

#[derive(Clone, Copy)]
enum SqlLexState {
    Normal,
    SingleQuoted,
    DoubleQuoted,
    BacktickQuoted,
    LineComment,
    BlockComment,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct QueryResult {
    pub rows_affected: u64,
    pub last_insert_id: Option<i64>,
}

pub(crate) fn render_sqlite_json_lookup(
    dialect: &dyn Dialect,
    column: &str,
    path: &[&str],
    operator: JsonOperator,
    value: &Value,
    binds: &mut Vec<Value>,
) -> Result<String> {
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
                let Value::String(_) = value else {
                    return Err(invalid_json_lookup_value(operator));
                };
                let type_path = bind_json_path(dialect, path, binds)?;
                let each_path = bind_json_path(dialect, path, binds)?;
                let key_placeholder = bind_value(dialect, binds, value.clone())?;
                return Ok(format!(
                    "json_type({column}, {type_path}) = 'object' AND EXISTS (SELECT 1 FROM json_each({column}, {each_path}) AS json_entry WHERE json_entry.key = {key_placeholder})"
                ));
            }
            let Value::Json(serde_json::Value::Array(keys)) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            if !keys.iter().all(serde_json::Value::is_string) {
                return Err(invalid_json_lookup_value(operator));
            }
            let type_path = bind_json_path(dialect, path, binds)?;
            let Value::Json(keys_value) = value else {
                unreachable!("key list was checked above")
            };
            let keys_json = serde_json::to_string(keys_value)
                .map_err(|error| Error::Query(format!("could not serialize JSON keys: {error}")))?;
            if operator == JsonOperator::HasAnyKeys {
                let each_path = bind_json_path(dialect, path, binds)?;
                let keys_placeholder = bind_value(dialect, binds, Value::String(keys_json))?;
                Ok(format!(
                    "json_type({column}, {type_path}) = 'object' AND EXISTS (SELECT 1 FROM json_each({column}, {each_path}) AS json_entry JOIN json_each({keys_placeholder}) AS json_key ON json_entry.key = json_key.value)"
                ))
            } else {
                let keys_placeholder = bind_value(dialect, binds, Value::String(keys_json))?;
                let each_path = bind_json_path(dialect, path, binds)?;
                Ok(format!(
                    "json_type({column}, {type_path}) = 'object' AND NOT EXISTS (SELECT 1 FROM json_each({keys_placeholder}) AS json_key WHERE NOT EXISTS (SELECT 1 FROM json_each({column}, {each_path}) AS json_entry WHERE json_entry.key = json_key.value))"
                ))
            }
        }
        JsonOperator::Gt | JsonOperator::Gte | JsonOperator::Lt | JsonOperator::Lte => {
            let Value::Json(serde_json::Value::Number(_)) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            let type_path = bind_json_path(dialect, path, binds)?;
            let value_path = bind_json_path(dialect, path, binds)?;
            let value_json =
                serde_json::to_string(json_lookup_value(value, operator)?).map_err(|error| {
                    Error::Query(format!("could not serialize JSON number: {error}"))
                })?;
            let number_placeholder = bind_value(dialect, binds, Value::String(value_json))?;
            let operator_sql = json_operator_sql(operator)?;
            Ok(format!(
                "json_type({column}, {type_path}) IN ('integer', 'real') AND json_extract({column}, {value_path}) {operator_sql} json_extract({number_placeholder}, '$')"
            ))
        }
        JsonOperator::Like
        | JsonOperator::StartsWith
        | JsonOperator::EndsWith
        | JsonOperator::StringContains => {
            let Value::String(input) = value else {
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
                    let placeholder = bind_value(dialect, binds, Value::String(input.clone()))?;
                    format!("{expression} LIKE {placeholder} ESCAPE '\\'")
                }
                JsonOperator::StartsWith => {
                    let length_placeholder =
                        bind_value(dialect, binds, Value::String(input.clone()))?;
                    let value_placeholder =
                        bind_value(dialect, binds, Value::String(input.clone()))?;
                    format!(
                        "substr({expression}, 1, length({length_placeholder})) = {value_placeholder}"
                    )
                }
                JsonOperator::EndsWith => {
                    let length_placeholder =
                        bind_value(dialect, binds, Value::String(input.clone()))?;
                    let value_placeholder =
                        bind_value(dialect, binds, Value::String(input.clone()))?;
                    format!(
                        "substr({expression}, length({second_expression}) - length({length_placeholder}) + 1) = {value_placeholder}"
                    )
                }
                JsonOperator::StringContains => {
                    let placeholder = bind_value(dialect, binds, Value::String(input.clone()))?;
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

pub(crate) fn render_postgres_json_lookup(
    dialect: &dyn Dialect,
    column: &str,
    path: &[&str],
    operator: JsonOperator,
    value: &Value,
    binds: &mut Vec<Value>,
) -> Result<String> {
    let column = dialect.quote_identifier(column)?;
    let mut path_placeholders = Vec::with_capacity(path.len());
    for segment in path {
        path_placeholders.push(bind_value(
            dialect,
            binds,
            Value::String((*segment).to_owned()),
        )?);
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
            let Value::Json(_) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            let placeholder = bind_value(dialect, binds, value.clone())?;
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
            let Value::String(_) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            let placeholder = bind_value(dialect, binds, value.clone())?;
            format!(
                "jsonb_typeof({expression}) = 'object' AND jsonb_exists({expression}, {placeholder})"
            )
        }
        JsonOperator::HasAnyKeys | JsonOperator::HasAllKeys => {
            let Value::Json(serde_json::Value::Array(keys)) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            if !keys.iter().all(serde_json::Value::is_string) {
                return Err(invalid_json_lookup_value(operator));
            }
            let placeholder = bind_value(dialect, binds, value.clone())?;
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
            let Value::Json(serde_json::Value::Number(_)) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            let placeholder = bind_value(dialect, binds, value.clone())?;
            format!(
                "jsonb_typeof({expression}) = 'number' AND {expression} {} {placeholder}",
                json_operator_sql(operator)?
            )
        }
        JsonOperator::Like
        | JsonOperator::StartsWith
        | JsonOperator::EndsWith
        | JsonOperator::StringContains => {
            let Value::String(input) = value else {
                return Err(invalid_json_lookup_value(operator));
            };
            let text_expression = format!("({expression} #>> '{{}}')");
            let placeholder = bind_value(dialect, binds, Value::String(input.clone()))?;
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

fn sqlite_json_tree_predicate(
    dialect: &dyn Dialect,
    column: &str,
    path: &[&str],
    candidate: &serde_json::Value,
    exact: bool,
    negate: bool,
    binds: &mut Vec<Value>,
) -> Result<String> {
    let type_path = if negate {
        Some(bind_json_path(dialect, path, binds)?)
    } else {
        None
    };
    let path_placeholder = bind_json_path(dialect, path, binds)?;
    let candidate = serde_json::to_string(candidate)
        .map_err(|error| Error::Query(format!("could not serialize JSON lookup value: {error}")))?;
    let candidate_placeholder = bind_value(dialect, binds, Value::String(candidate))?;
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

fn bind_json_path(dialect: &dyn Dialect, path: &[&str], binds: &mut Vec<Value>) -> Result<String> {
    let json_path = if path.is_empty() {
        "$".to_owned()
    } else {
        format!("$.{}", path.join("."))
    };
    bind_value(dialect, binds, Value::String(json_path))
}

fn bind_value(dialect: &dyn Dialect, binds: &mut Vec<Value>, value: Value) -> Result<String> {
    binds.push(value);
    dialect.placeholder_for_value(binds.len(), binds.last().expect("value was just pushed"))
}

fn json_lookup_value(value: &Value, operator: JsonOperator) -> Result<&serde_json::Value> {
    match value {
        Value::Json(value) => Ok(value),
        _ => Err(invalid_json_lookup_value(operator)),
    }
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

pub struct SelectBuilder<'a> {
    dialect: &'a dyn Dialect,
    table: String,
    columns: Vec<String>,
    default_columns: Vec<String>,
    json_columns: Vec<String>,
    conditions: Vec<Condition>,
    order: Vec<(String, SortDirection)>,
    limit: Option<u64>,
    offset: Option<u64>,
}

impl<'a> SelectBuilder<'a> {
    pub fn from(dialect: &'a dyn Dialect, table: &str) -> Self {
        Self {
            dialect,
            table: table.to_owned(),
            columns: Vec::new(),
            default_columns: Vec::new(),
            json_columns: Vec::new(),
            conditions: Vec::new(),
            order: Vec::new(),
            limit: None,
            offset: None,
        }
    }

    pub fn select(mut self, column: &str) -> Self {
        self.columns.push(column.to_owned());
        self
    }

    pub(crate) fn with_model_fields(mut self, fields: &[crate::FieldInfo]) -> Self {
        self.default_columns = fields
            .iter()
            .map(|field| field.column_name.to_owned())
            .collect();
        self.json_columns = fields
            .iter()
            .filter(|field| field.field_type == crate::FieldType::Json)
            .map(|field| field.column_name.to_owned())
            .collect();
        self
    }

    pub fn filter(mut self, condition: Condition) -> Self {
        self.conditions.push(condition);
        self
    }

    pub fn order_by(mut self, order: OrderBy) -> Self {
        self.order
            .push((order.field().name().to_owned(), order.direction()));
        self
    }

    pub fn order_by_name(mut self, column: &str, direction: SortDirection) -> Self {
        self.order.push((column.to_owned(), direction));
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

    pub fn build(self) -> Result<Statement> {
        let table = validate_identifier(self.dialect, &self.table)?;
        let selected_columns = if self.columns.is_empty() {
            &self.default_columns
        } else {
            &self.columns
        };
        let columns = if selected_columns.is_empty() {
            "*".to_owned()
        } else {
            selected_columns
                .iter()
                .map(|column| {
                    let quoted = validate_identifier(self.dialect, column)?;
                    if self.json_columns.iter().any(|json| json == column)
                        && self.dialect.name() == "postgres"
                    {
                        Ok(format!("{quoted}::text AS {quoted}"))
                    } else {
                        Ok(quoted)
                    }
                })
                .collect::<Result<Vec<_>>>()?
                .join(", ")
        };
        let mut statement = Statement {
            sql: format!("SELECT {columns} FROM {table}"),
            binds: Vec::new(),
        };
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
                .map(|(column, direction)| {
                    Ok(format!(
                        "{} {}",
                        validate_identifier(self.dialect, column)?,
                        match direction {
                            SortDirection::Asc => "ASC",
                            SortDirection::Desc => "DESC",
                        }
                    ))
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
        Ok(statement)
    }
}

pub(crate) fn build_create_table(
    dialect: &dyn Dialect,
    model: &crate::ModelInfo,
) -> Result<Statement> {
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
    })
}

pub(crate) fn build_column_definition(
    dialect: &dyn Dialect,
    field: &crate::FieldInfo,
) -> Result<String> {
    let name = validate_identifier(dialect, field.column_name)?;
    let mut definition = if field.auto_increment && field.primary_key {
        format!("{name} {}", dialect.auto_increment_primary_key())
    } else {
        format!("{name} {}", dialect.column_type_for_field(field)?)
    };
    if field.primary_key && !field.auto_increment {
        definition.push_str(" PRIMARY KEY");
    }
    if field.unique {
        definition.push_str(" UNIQUE");
    }
    if !field.nullable && !field.primary_key {
        definition.push_str(" NOT NULL");
    }
    Ok(definition)
}

pub(crate) fn insert_statement(
    dialect: &dyn Dialect,
    model: &crate::ModelInfo,
    values: &[(&'static str, Value)],
) -> Result<Statement> {
    let fields = model
        .fields
        .iter()
        .filter(|field| {
            !(field.auto_increment
                && matches!(field_value(field.rust_name, values), Some(Value::Null(_))))
        })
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
                dialect.placeholder_for_value(binds.len(), value)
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
    {
        sql.push_str(&format!(
            " RETURNING {}",
            validate_identifier(dialect, primary_key)?
        ));
    }
    Ok(Statement { sql, binds })
}

pub(crate) fn update_statement(
    dialect: &dyn Dialect,
    model: &crate::ModelInfo,
    values: &[(&'static str, Value)],
    id: Value,
    expected_version: Option<i64>,
) -> Result<Statement> {
    let primary_key = model.primary_key.ok_or(Error::MissingPrimaryKey)?;
    let mut binds = Vec::new();
    let mut assignments = Vec::new();
    for field in model.fields {
        if field.primary_key || field.auto_increment || field.soft_delete || field.version {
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
            assignments.push(format!(
                "{} = {}",
                validate_identifier(dialect, field.column_name)?,
                dialect.placeholder_for_value(binds.len(), value)?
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
    let mut where_clause = format!(
        "{} = {}",
        validate_identifier(dialect, primary_key)?,
        dialect.placeholder(binds.len())
    );
    if let (Some(version_column), Some(expected)) = (model.version_field, expected_version) {
        binds.push(Value::I64(expected));
        where_clause.push_str(&format!(
            " AND {} = {}",
            validate_identifier(dialect, version_column)?,
            dialect.placeholder(binds.len())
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
    })
}

pub(crate) fn delete_statement(
    dialect: &dyn Dialect,
    model: &crate::ModelInfo,
    id: Value,
    version: Option<i64>,
) -> Result<Statement> {
    let primary_key = model.primary_key.ok_or(Error::MissingPrimaryKey)?;
    let mut binds = vec![id];
    let mut where_clause = format!(
        "{} = {}",
        validate_identifier(dialect, primary_key)?,
        dialect.placeholder(1)
    );
    if let Some(version_column) = model.version_field
        && let Some(expected) = version
    {
        binds.push(Value::I64(expected));
        where_clause.push_str(&format!(
            " AND {} = {}",
            validate_identifier(dialect, version_column)?,
            dialect.placeholder(2)
        ));
    }
    let sql = if let Some(soft_delete) = model.soft_delete_field {
        let soft_delete_field = model
            .fields
            .iter()
            .find(|field| field.column_name == soft_delete)
            .ok_or_else(|| Error::Query("soft-delete field metadata is invalid".to_owned()))?;
        let version_assignment = model
            .version_field
            .map(|column| {
                let column = validate_identifier(dialect, column)?;
                Ok::<_, Error>(format!(", {column} = {column} + 1"))
            })
            .transpose()?
            .unwrap_or_default();
        format!(
            "UPDATE {} SET {} = {}{version_assignment} WHERE {where_clause} AND {} IS NULL",
            validate_identifier(dialect, model.table_name)?,
            validate_identifier(dialect, soft_delete)?,
            dialect.current_value(soft_delete_field.field_type),
            validate_identifier(dialect, soft_delete)?
        )
    } else {
        format!(
            "DELETE FROM {} WHERE {where_clause}",
            validate_identifier(dialect, model.table_name)?
        )
    };
    Ok(Statement { sql, binds })
}

fn field_value<'a>(name: &str, values: &'a [(&'static str, Value)]) -> Option<&'a Value> {
    values
        .iter()
        .find_map(|(field, value)| (*field == name).then_some(value))
}
