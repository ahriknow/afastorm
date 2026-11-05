use afastorm::{
    Condition, Dialect, Field, JsonOperator, PostgresDialect, SqliteDialect, Statement, Value,
};

#[test]
fn quotes_identifiers_and_renders_driver_placeholders() {
    assert_eq!(
        PostgresDialect.quote_identifier("user_name").unwrap(),
        "\"user_name\""
    );
    assert_eq!(PostgresDialect.placeholder(2), "$2");
    assert_eq!(SqliteDialect.placeholder(2), "?");
    assert!(
        SqliteDialect
            .quote_identifier("users; DROP TABLE users")
            .is_err()
    );
}

#[test]
fn postgres_rewrites_only_sql_parameter_placeholders() {
    let statement = Statement::from_sql(
        &PostgresDialect,
        "SELECT '?' AS literal, \"?\" AS quoted /* ? */ FROM users WHERE id = ? -- ?\nAND name = ?",
        vec![Value::I64(4), Value::String("Ada".to_owned())],
    )
    .expect("valid parameterized SQL");
    assert_eq!(
        statement.sql,
        "SELECT '?' AS literal, \"?\" AS quoted /* ? */ FROM users WHERE id = $1 -- ?\nAND name = $2"
    );
}

#[test]
fn postgres_placeholder_rewrite_preserves_unicode() {
    let statement = Statement::from_sql(
        &PostgresDialect,
        "SELECT '标题?' AS label WHERE name = ?",
        vec![Value::String("Ada".to_owned())],
    )
    .expect("valid parameterized SQL");
    assert_eq!(statement.sql, "SELECT '标题?' AS label WHERE name = $1");
}

#[test]
fn conditions_use_bound_values() {
    let statement = afastorm::SelectBuilder::from(&PostgresDialect, "users")
        .filter(Field::new("name").eq("Ada"))
        .filter(Field::new("active").is_true())
        .build()
        .unwrap();
    assert_eq!(
        statement.sql,
        "SELECT * FROM \"users\" WHERE \"name\" = $1 AND \"active\" = $2"
    );
    assert_eq!(
        statement.binds,
        vec![Value::String("Ada".to_owned()), Value::Bool(true)]
    );
}

#[test]
fn postgres_json_values_get_jsonb_casts() {
    let value = serde_json::json!({"state": "ready"});
    let statement = Statement::from_sql(
        &PostgresDialect,
        "SELECT ?",
        vec![Value::Json(value.clone())],
    )
    .unwrap();
    assert_eq!(statement.sql, "SELECT $1::JSONB");

    let statement = afastorm::SelectBuilder::from(&PostgresDialect, "events")
        .filter(Field::new("payload").eq(value.clone()))
        .build()
        .unwrap();
    assert_eq!(
        statement.sql,
        "SELECT * FROM \"events\" WHERE \"payload\" = $1::JSONB"
    );
    assert_eq!(statement.binds, vec![Value::Json(value)]);
    assert_eq!(
        PostgresDialect.column_type(afastorm::FieldType::Json),
        "JSONB"
    );
}

#[test]
fn postgres_jsonb_operators_are_not_mistaken_for_bind_placeholders() {
    let statement = Statement::from_sql(
        &PostgresDialect,
        "SELECT payload ? 'active', payload ?| array['admin'] FROM events WHERE id = ?",
        vec![Value::I64(12)],
    )
    .unwrap();
    assert_eq!(
        statement.sql,
        "SELECT payload ? 'active', payload ?| array['admin'] FROM events WHERE id = $1"
    );
}

#[test]
fn json_path_conditions_render_bound_parameters_per_dialect() {
    let condition = Condition::json_lookup(
        Field::new("payload"),
        &["settings", "age"],
        JsonOperator::Gt,
        Value::Json(serde_json::json!(18)),
    );
    let postgres = afastorm::SelectBuilder::from(&PostgresDialect, "events")
        .filter(condition.clone())
        .build()
        .unwrap();
    assert_eq!(
        postgres.sql,
        "SELECT * FROM \"events\" WHERE jsonb_typeof(jsonb_extract_path(\"payload\"::JSONB, $1, $2)) = 'number' AND jsonb_extract_path(\"payload\"::JSONB, $1, $2) > $3::JSONB"
    );
    assert_eq!(
        postgres.binds,
        vec![
            Value::String("settings".to_owned()),
            Value::String("age".to_owned()),
            Value::Json(serde_json::json!(18))
        ]
    );

    let sqlite = afastorm::SelectBuilder::from(&SqliteDialect, "events")
        .filter(condition)
        .build()
        .unwrap();
    assert_eq!(
        sqlite.sql,
        "SELECT * FROM \"events\" WHERE json_type(\"payload\", ?) IN ('integer', 'real') AND json_extract(\"payload\", ?) > json_extract(?, '$')"
    );
    assert_eq!(
        sqlite.binds,
        vec![
            Value::String("$.settings.age".to_owned()),
            Value::String("$.settings.age".to_owned()),
            Value::String("18".to_owned())
        ]
    );
}

#[cfg(feature = "postgres")]
#[test]
fn postgres_array_and_range_parameters_receive_native_type_casts() {
    use afastorm::{IntoValue, PgArray, PgRange};

    let array = Statement::from_sql(
        &PostgresDialect,
        "SELECT ?",
        vec![PgArray::new(vec![1_i32, 2]).into_value()],
    )
    .unwrap();
    assert_eq!(array.sql, "SELECT $1::INT4[]");

    let range = Statement::from_sql(
        &PostgresDialect,
        "SELECT ?",
        vec![PgRange::from(1_i32..5).into_value()],
    )
    .unwrap();
    assert_eq!(range.sql, "SELECT $1::INT4RANGE");
}

#[cfg(feature = "postgres")]
#[test]
fn postgres_array_and_range_casts_reject_untrusted_type_names() {
    let array = Value::PostgresArray {
        element_type: "INT4[]); DROP TABLE users; --".to_owned(),
        text: "{1}".to_owned(),
        is_null: false,
    };
    assert!(Statement::from_sql(&PostgresDialect, "SELECT ?", vec![array]).is_err());

    let range = Value::PostgresRange {
        range_type: "INT4RANGE); DROP TABLE users; --".to_owned(),
        text: "[1,2)".to_owned(),
        is_null: false,
    };
    assert!(Statement::from_sql(&PostgresDialect, "SELECT ?", vec![range]).is_err());
}

#[cfg(all(feature = "postgres", feature = "derive"))]
#[derive(afastorm::Model)]
struct NullablePostgresValues {
    array: Option<afastorm::PgArray<String>>,
    range: Option<afastorm::PgRange<i32>>,
}

#[cfg(all(feature = "postgres", feature = "derive"))]
#[test]
fn derived_nullable_postgres_arrays_and_ranges_keep_their_types() {
    use afastorm::Model;

    let values = NullablePostgresValues {
        array: None,
        range: None,
    }
    .values()
    .into_iter()
    .map(|(_, value)| value)
    .collect();
    let statement = Statement::from_sql(&PostgresDialect, "SELECT ?, ?", values).unwrap();
    assert_eq!(statement.sql, "SELECT $1::TEXT[], $2::INT4RANGE");
}
