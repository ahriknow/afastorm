#[cfg(feature = "mysql")]
use afastorm::MysqlDialect;
#[cfg(feature = "postgres")]
use afastorm::{BindValue, Field, Statement};
#[cfg(all(feature = "postgres", feature = "sqlite"))]
use afastorm::{Condition, JsonOperator};
use afastorm::{Dialect, PostgresDialect, SqliteDialect};

#[cfg(feature = "postgres")]
fn postgres_field(postgres_type: &'static str) -> afastorm::FieldInfo {
    afastorm::FieldInfo {
        rust_name: "field",
        column_name: "field",
        field_type: afastorm::FieldType::String,
        nullable: true,
        primary_key: false,
        auto_increment: false,
        unique: false,
        soft_delete: false,
        version: false,
        auto_create: false,
        auto_update: false,
        default: None,
        generated_lowercase_of: None,
        postgres_type: Some(postgres_type),
        varchar_length: None,
        text: false,
    }
}

#[cfg(feature = "postgres")]
#[test]
fn custom_postgres_types_allow_bounded_length_and_precision_forms() {
    for type_name in ["VARCHAR(32)", "CHAR(8)", "NUMERIC(12,2)", "VARCHAR(1)[]"] {
        let field = postgres_field(type_name);
        assert_eq!(
            PostgresDialect.column_type_for_field(&field).unwrap(),
            type_name
        );
    }

    for type_name in [
        "VARCHAR()",
        "VARCHAR(32)); DROP TABLE users; --",
        "NUMERIC(12,2,3)",
        "NUMERIC(,2)",
        "NUMERIC(12,)",
        "CHAR(1)(2)",
    ] {
        let field = postgres_field(type_name);
        assert!(
            PostgresDialect.column_type_for_field(&field).is_err(),
            "{type_name} should be rejected"
        );
    }
}

#[cfg(feature = "postgres")]
#[test]
fn custom_postgres_types_accept_bare_names_and_reject_unknown_bases() {
    for type_name in [
        "BOOL",
        "BOOLEAN",
        "INT2",
        "SMALLINT",
        "INT4",
        "INTEGER",
        "INT8",
        "BIGINT",
        "TEXT",
        "JSON",
        "JSONB",
        "UUID",
        "INET",
        "NUMERIC",
        "INT4RANGE",
        "NUMRANGE",
    ] {
        let field = postgres_field(type_name);
        assert_eq!(
            PostgresDialect.column_type_for_field(&field).unwrap(),
            type_name
        );
    }

    for type_name in ["SERIAL", "UNKNOWN_TYPE", "VECTOR(3)", "VOID"] {
        let field = postgres_field(type_name);
        assert!(
            PostgresDialect.column_type_for_field(&field).is_err(),
            "{type_name} should be rejected"
        );
    }
}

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

#[cfg(feature = "mysql")]
#[test]
fn mysql_uses_question_placeholders_and_backticks() {
    assert_eq!(MysqlDialect.placeholder(3), "?");
    assert_eq!(
        MysqlDialect.quote_identifier("mysql_user").unwrap(),
        "`mysql_user`"
    );
    assert!(
        MysqlDialect
            .quote_identifier("users; DROP TABLE users")
            .is_err()
    );
    assert_eq!(MysqlDialect.column_type(afastorm::FieldType::Json), "JSON");
}

#[cfg(feature = "mysql")]
#[test]
fn mysql_strings_are_indexable_and_unique_builds_valid_column_definitions() {
    let string_field = afastorm::FieldInfo {
        rust_name: "username",
        column_name: "username",
        field_type: afastorm::FieldType::String,
        nullable: false,
        primary_key: false,
        auto_increment: false,
        unique: true,
        soft_delete: false,
        version: false,
        auto_create: false,
        auto_update: false,
        default: None,
        generated_lowercase_of: None,
        postgres_type: None,
        varchar_length: None,
        text: false,
    };

    assert_eq!(
        MysqlDialect.column_type_for_field(&string_field).unwrap(),
        "VARCHAR(255)"
    );
}

#[cfg(all(feature = "mysql", feature = "derive"))]
#[derive(afastorm::Model)]
#[orm(table = "mysql_unique_strings")]
struct MysqlUniqueString {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(unique)]
    username: String,
    #[orm(length = 512)]
    title: String,
    #[orm(text)]
    description: String,
}

#[cfg(all(feature = "mysql", feature = "derive"))]
#[tokio::test]
async fn mysql_unique_string_schema_uses_varchar() {
    let orm =
        afastorm::Orm::<sqlx::MySql>::connect_lazy("mysql://user:password@127.0.0.1:3306/database")
            .unwrap()
            .with_models(afastorm::ModelRegistry::new().register::<MysqlUniqueString>());
    let snapshot = orm.schema_snapshot().unwrap();
    let model = snapshot
        .models
        .iter()
        .find(|model| model.table_name == "mysql_unique_strings")
        .unwrap();
    assert!(model.create_sql.contains("`username` VARCHAR(255) UNIQUE"));
    assert!(model.create_sql.contains("`title` VARCHAR(512)"));
    assert!(model.create_sql.contains("`description` TEXT"));
    assert!(!model.create_sql.contains("`username` TEXT"));
}

#[cfg(all(feature = "mysql", feature = "derive"))]
#[derive(afastorm::Model)]
#[orm(table = "mysql_schema_indexes", index(owner_id, slug), unique)]
struct MysqlSchemaIndex {
    #[orm(primary_key)]
    id: i64,
    #[orm(column = "owner_key")]
    owner_id: String,
    slug: String,
    #[orm(index)]
    email: String,
}

#[cfg(all(feature = "mysql", feature = "derive"))]
#[tokio::test]
async fn mysql_generates_indexes_from_model_and_field_attributes() {
    let orm =
        afastorm::Orm::<sqlx::MySql>::connect_lazy("mysql://user:password@127.0.0.1:3306/database")
            .unwrap()
            .with_models(afastorm::ModelRegistry::new().register::<MysqlSchemaIndex>());
    let snapshot = orm.schema_snapshot().unwrap();

    assert_eq!(snapshot.indexes.len(), 2);
    assert!(
        snapshot.indexes[0]
            .create_sql
            .contains("CREATE UNIQUE INDEX")
    );
    assert!(
        snapshot.indexes[0]
            .create_sql
            .contains("`owner_key`, `slug`")
    );
    assert_eq!(
        snapshot.indexes[0].name,
        "uq_mysql_schema_indexes_owner_key_slug"
    );
    assert_eq!(snapshot.indexes[1].name, "idx_mysql_schema_indexes_email");
    assert!(snapshot.indexes[1].create_sql.contains("CREATE INDEX"));
}

#[cfg(all(feature = "mysql", feature = "derive"))]
#[derive(afastorm::Model)]
#[orm(table = "mysql_text_unique")]
struct MysqlTextUnique {
    #[orm(primary_key, auto_increment)]
    id: Option<i64>,
    #[orm(unique, text)]
    body: String,
}

#[cfg(all(feature = "mysql", feature = "derive"))]
#[tokio::test]
async fn mysql_text_unique_schema_is_rejected() {
    let orm =
        afastorm::Orm::<sqlx::MySql>::connect_lazy("mysql://user:password@127.0.0.1:3306/database")
            .unwrap()
            .with_models(afastorm::ModelRegistry::new().register::<MysqlTextUnique>());
    assert!(orm.schema_snapshot().is_err());
}

#[test]
#[cfg(feature = "postgres")]
fn postgres_rewrites_only_sql_parameter_placeholders() {
    let statement = Statement::<sqlx::Postgres>::from_sql(
        &PostgresDialect,
        "SELECT '?' AS literal, \"?\" AS quoted /* ? */ FROM users WHERE id = ? -- ?\nAND name = ?",
        vec![BindValue::new(4_i64), BindValue::new("Ada".to_owned())],
    )
    .expect("valid parameterized SQL");
    assert_eq!(
        statement.sql,
        "SELECT '?' AS literal, \"?\" AS quoted /* ? */ FROM users WHERE id = $1 -- ?\nAND name = $2"
    );
}

#[test]
#[cfg(feature = "postgres")]
fn postgres_dollar_quoted_bodies_do_not_use_query_placeholders() {
    let statement = Statement::<sqlx::Postgres>::from_sql(
        &PostgresDialect,
        "DO $$ BEGIN PERFORM '?'; END $$; SELECT ?",
        vec![BindValue::new(4_i64)],
    )
    .expect("dollar-quoted body does not contain bind placeholders");
    assert_eq!(statement.sql, "DO $$ BEGIN PERFORM '?'; END $$; SELECT $1");
}

#[test]
#[cfg(feature = "postgres")]
fn postgres_placeholder_rewrite_preserves_unicode() {
    let statement = Statement::<sqlx::Postgres>::from_sql(
        &PostgresDialect,
        "SELECT '标题?' AS label WHERE name = ?",
        vec![BindValue::new("Ada".to_owned())],
    )
    .expect("valid parameterized SQL");
    assert_eq!(statement.sql, "SELECT '标题?' AS label WHERE name = $1");
}

#[test]
#[cfg(feature = "postgres")]
fn conditions_use_bound_values() {
    let statement = afastorm::SelectBuilder::<sqlx::Postgres>::from(&PostgresDialect, "users")
        .filter(Field::new("name").eq("Ada"))
        .filter(Field::new("active").is_true())
        .build()
        .unwrap();
    assert_eq!(
        statement.sql,
        "SELECT * FROM \"users\" WHERE \"name\" = $1 AND \"active\" = $2"
    );
    assert_eq!(statement.binds.len(), 2);
}

#[test]
#[cfg(feature = "postgres")]
fn joins_quote_qualified_identifiers() {
    let statement = afastorm::SelectBuilder::<sqlx::Postgres>::from(&PostgresDialect, "users")
        .select(afastorm::Field::new("users.name"))
        .left_join("profiles", "users.id", "profiles.user_id")
        .filter(Field::new("users.active").is_true())
        .build()
        .unwrap();

    assert_eq!(
        statement.sql,
        "SELECT \"users\".\"name\" FROM \"users\" LEFT JOIN \"profiles\" ON \"users\".\"id\" = \"profiles\".\"user_id\" WHERE \"users\".\"active\" = $1"
    );
    assert_eq!(statement.binds.len(), 1);

    assert!(
        afastorm::SelectBuilder::<sqlx::Postgres>::from(&PostgresDialect, "users")
            .join("profiles; DROP TABLE users", "users.id", "profiles.user_id")
            .build()
            .is_err()
    );
}

#[test]
#[cfg(feature = "postgres")]
fn row_locking_is_supported_only_by_postgres() {
    let statement = afastorm::SelectBuilder::<sqlx::Postgres>::from(&PostgresDialect, "users")
        .select(afastorm::Field::new("id"))
        .filter(Field::new("id").eq(1_i64))
        .for_update()
        .build()
        .unwrap();
    assert_eq!(
        statement.sql,
        "SELECT \"id\" FROM \"users\" WHERE \"id\" = $1 FOR UPDATE"
    );

    #[cfg(feature = "sqlite")]
    assert!(
        afastorm::SelectBuilder::<sqlx::Sqlite>::from(&SqliteDialect, "users")
            .select(afastorm::Field::new("id"))
            .for_update()
            .build()
            .is_err()
    );
}

#[test]
#[cfg(all(feature = "sqlite", not(feature = "postgres")))]
fn row_locking_is_not_supported_by_sqlite() {
    assert!(
        afastorm::SelectBuilder::<sqlx::Sqlite>::from(&SqliteDialect, "users")
            .select(afastorm::Field::new("id"))
            .for_update()
            .build()
            .is_err()
    );
}

#[test]
#[cfg(feature = "postgres")]
fn typed_write_builders_render_values_and_column_joins() {
    let insert = afastorm::InsertBuilder::<sqlx::Postgres>::into(&PostgresDialect, "users")
        .value("name", "Ada".to_owned())
        .value("active", true)
        .returning("id")
        .build()
        .unwrap();
    assert_eq!(
        insert.sql,
        "INSERT INTO \"users\" (\"name\", \"active\") VALUES ($1, $2) RETURNING \"id\""
    );
    assert_eq!(insert.binds.len(), 2);

    let insert = afastorm::InsertBuilder::<sqlx::Postgres>::into(&PostgresDialect, "role_grants")
        .value("role_tid", "role-tid".to_owned())
        .current_timestamp("granted_at")
        .build()
        .unwrap();
    assert_eq!(
        insert.sql,
        "INSERT INTO \"role_grants\" (\"role_tid\", \"granted_at\") VALUES ($1, CURRENT_TIMESTAMP)"
    );
    assert_eq!(insert.binds.len(), 1);

    let update = afastorm::UpdateBuilder::<sqlx::Postgres>::table(&PostgresDialect, "users")
        .set("name", "Grace".to_owned())
        .set_current_timestamp("updated_at")
        .filter(Field::new("id").eq(7_i64))
        .build()
        .unwrap();
    assert_eq!(
        update.sql,
        "UPDATE \"users\" SET \"name\" = $1, \"updated_at\" = CURRENT_TIMESTAMP WHERE \"id\" = $2"
    );
    assert_eq!(update.binds.len(), 2);

    let delete = afastorm::DeleteBuilder::<sqlx::Postgres>::from(&PostgresDialect, "users")
        .filter(Field::new("id").eq(7_i64))
        .build()
        .unwrap();
    assert_eq!(delete.sql, "DELETE FROM \"users\" WHERE \"id\" = $1");
    assert!(
        afastorm::DeleteBuilder::<sqlx::Postgres>::from(&PostgresDialect, "users")
            .build()
            .is_err()
    );

    let select = afastorm::SelectBuilder::<sqlx::Postgres>::from(&PostgresDialect, "approvals")
        .select(afastorm::Field::new("approvals.id"))
        .join(
            "approval_types",
            "approval_types.enterprise_id",
            "approvals.enterprise_id",
        )
        .filter(Field::new("approval_types.code").column_eq("approvals.type"))
        .build()
        .unwrap();
    assert_eq!(
        select.sql,
        "SELECT \"approvals\".\"id\" FROM \"approvals\" INNER JOIN \"approval_types\" ON \"approval_types\".\"enterprise_id\" = \"approvals\".\"enterprise_id\" WHERE \"approval_types\".\"code\" = \"approvals\".\"type\""
    );
}

#[test]
#[cfg(feature = "postgres")]
fn field_value_lists_render_individual_typed_parameters() {
    let statement = afastorm::SelectBuilder::<sqlx::Postgres>::from(&PostgresDialect, "roles")
        .filter(Field::new("code").in_values(["owner", "admin"]))
        .filter(Field::new("status").not_in_values([0_i16, 3_i16]))
        .build()
        .unwrap();
    assert_eq!(
        statement.sql,
        "SELECT * FROM \"roles\" WHERE \"code\" IN ($1, $2) AND \"status\" NOT IN ($3, $4)"
    );
    assert_eq!(statement.binds.len(), 4);

    let statement = afastorm::SelectBuilder::<sqlx::Postgres>::from(&PostgresDialect, "roles")
        .filter(Field::new("code").in_values::<sqlx::Postgres, String>([]))
        .build()
        .unwrap();
    assert_eq!(statement.sql, "SELECT * FROM \"roles\" WHERE 1=0");
}

#[test]
#[cfg(feature = "postgres")]
fn count_selection_is_rendered_by_the_query_builder() {
    let statement = afastorm::SelectBuilder::<sqlx::Postgres>::from(&PostgresDialect, "files")
        .select_count()
        .filter(Field::new("deleted_at").is_null())
        .build()
        .unwrap();
    assert_eq!(
        statement.sql,
        "SELECT COUNT(*) FROM \"files\" WHERE \"deleted_at\" IS NULL"
    );

    assert!(
        afastorm::SelectBuilder::<sqlx::Postgres>::from(&PostgresDialect, "files")
            .select_count()
            .select(afastorm::Field::new("id"))
            .build()
            .is_err()
    );
}

#[test]
#[cfg(feature = "postgres")]
fn case_insensitive_search_and_priority_order_are_rendered_portably() {
    let statement = afastorm::SelectBuilder::<sqlx::Postgres>::from(&PostgresDialect, "members")
        .filter(Field::new("display_name").ilike("%ada%"))
        .order_by_one_first("status")
        .order_by_name("display_name", afastorm::SortDirection::Asc)
        .build()
        .unwrap();
    assert_eq!(
        statement.sql,
        "SELECT * FROM \"members\" WHERE LOWER(\"display_name\") LIKE LOWER($1) ORDER BY \"status\" = 1 DESC, \"display_name\" ASC"
    );
    assert_eq!(statement.binds.len(), 1);
}

#[test]
#[cfg(feature = "postgres")]
fn postgres_json_values_get_jsonb_casts() {
    let value = serde_json::json!({"state": "ready"});
    let statement = Statement::<sqlx::Postgres>::from_sql(
        &PostgresDialect,
        "SELECT ?",
        vec![BindValue::new(sqlx::types::Json(value.clone()))],
    )
    .unwrap();
    assert_eq!(statement.sql, "SELECT $1::JSONB");

    let statement = afastorm::SelectBuilder::<sqlx::Postgres>::from(&PostgresDialect, "events")
        .filter(Field::new("payload").eq(value.clone()))
        .build()
        .unwrap();
    assert_eq!(
        statement.sql,
        "SELECT * FROM \"events\" WHERE \"payload\" = $1::JSONB"
    );
    assert_eq!(statement.binds.len(), 1);
    assert_eq!(
        PostgresDialect.column_type(afastorm::FieldType::Json),
        "JSONB"
    );
}

#[test]
#[cfg(feature = "postgres")]
fn postgres_jsonb_operators_are_not_mistaken_for_bind_placeholders() {
    let statement = Statement::<sqlx::Postgres>::from_sql(
        &PostgresDialect,
        "SELECT payload ? 'active', payload ?| array['admin'] FROM events WHERE id = ?",
        vec![BindValue::new(12_i64)],
    )
    .unwrap();
    assert_eq!(
        statement.sql,
        "SELECT payload ? 'active', payload ?| array['admin'] FROM events WHERE id = $1"
    );
}

#[test]
#[cfg(all(feature = "postgres", feature = "sqlite"))]
fn json_path_conditions_render_bound_parameters_per_dialect() {
    let condition = Condition::<sqlx::Postgres>::json_lookup(
        Field::new("payload"),
        &["settings", "age"],
        JsonOperator::Gt,
        serde_json::json!(18),
    );
    let postgres = afastorm::SelectBuilder::<sqlx::Postgres>::from(&PostgresDialect, "events")
        .filter(condition.clone())
        .build()
        .unwrap();
    assert_eq!(
        postgres.sql,
        "SELECT * FROM \"events\" WHERE jsonb_typeof(jsonb_extract_path(\"payload\"::JSONB, $1, $2)) = 'number' AND jsonb_extract_path(\"payload\"::JSONB, $1, $2) > $3::JSONB"
    );
    assert_eq!(postgres.binds.len(), 3);

    let sqlite = afastorm::SelectBuilder::<sqlx::Sqlite>::from(&SqliteDialect, "events")
        .filter(Condition::<sqlx::Sqlite>::json_lookup(
            Field::new("payload"),
            &["settings", "age"],
            JsonOperator::Gt,
            serde_json::json!(18),
        ))
        .build()
        .unwrap();
    assert_eq!(
        sqlite.sql,
        "SELECT * FROM \"events\" WHERE json_type(\"payload\", ?) IN ('integer', 'real') AND json_extract(\"payload\", ?) > json_extract(?, '$')"
    );
    assert_eq!(sqlite.binds.len(), 3);
}

#[cfg(feature = "postgres")]
#[test]
fn postgres_array_and_range_parameters_receive_native_type_casts() {
    use afastorm::PgRange;

    let array = Statement::<sqlx::Postgres>::from_sql(
        &PostgresDialect,
        "SELECT ?",
        vec![BindValue::new(vec![1_i32, 2])],
    )
    .unwrap();
    assert_eq!(array.sql, "SELECT $1::INT4[]");

    let range = Statement::<sqlx::Postgres>::from_sql(
        &PostgresDialect,
        "SELECT ?",
        vec![BindValue::new(PgRange::from(1_i32..5))],
    )
    .unwrap();
    assert_eq!(range.sql, "SELECT $1::INT4RANGE");
}

#[cfg(all(feature = "postgres", feature = "derive"))]
#[derive(afastorm::Model)]
struct NullablePostgresValues {
    array: Option<Vec<String>>,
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
    let statement =
        Statement::<sqlx::Postgres>::from_sql(&PostgresDialect, "SELECT ?, ?", values).unwrap();
    assert_eq!(statement.sql, "SELECT $1::TEXT[], $2::INT4RANGE");
}
