#![cfg(feature = "migrate")]

#[cfg(feature = "sqlite")]
use afastorm::Orm;
use afastorm::{Error, SchemaField, SchemaModel, SchemaSnapshot, migration};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn temp_dir(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "afastorm-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos()
    ))
}

fn schema(models: Vec<SchemaModel>) -> SchemaSnapshot {
    SchemaSnapshot {
        format_version: 1,
        driver: "sqlite".to_owned(),
        models,
    }
}

fn model(table_name: &str, fields: Vec<SchemaField>) -> SchemaModel {
    let columns = if fields.is_empty() {
        "\"id\" INTEGER".to_owned()
    } else {
        fields
            .iter()
            .map(|field| field.definition.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    SchemaModel {
        table_name: table_name.to_owned(),
        create_sql: format!("CREATE TABLE IF NOT EXISTS \"{table_name}\" ({columns})"),
        fields,
    }
}

fn field(name: &str, definition: &str, nullable: bool, unique: bool) -> SchemaField {
    SchemaField {
        column_name: name.to_owned(),
        definition: definition.to_owned(),
        nullable,
        unique,
    }
}

fn cleanup(path: &Path) {
    if path.exists() {
        fs::remove_dir_all(path).expect("remove temporary test directory");
    }
}

#[test]
fn splits_sql_without_breaking_quoted_semicolons_or_comments() {
    assert_eq!(
        migration::split_sql("SELECT ';'; -- ;\n SELECT 'a'';b'; /* ; */ SELECT 3;"),
        vec!["SELECT ';'", "-- ;\n SELECT 'a'';b'", "/* ; */ SELECT 3"]
    );
    assert!(migration::split_sql(" ; \n ; ").is_empty());
}

#[test]
fn generates_add_drop_and_reviewed_postgres_type_change_sql() {
    let previous = schema(vec![model(
        "users",
        vec![
            field("id", "\"id\" INTEGER PRIMARY KEY", false, false),
            field("legacy", "\"legacy\" TEXT", true, false),
        ],
    )]);
    let current = schema(vec![model(
        "users",
        vec![
            field("id", "\"id\" INTEGER PRIMARY KEY", false, false),
            field("nickname", "\"nickname\" TEXT", true, false),
        ],
    )]);
    let (up, down) = migration::diff_schema(Some(&previous), &current).unwrap();
    assert_eq!(
        up,
        vec![
            "ALTER TABLE \"users\" DROP COLUMN \"legacy\"",
            "ALTER TABLE \"users\" ADD COLUMN \"nickname\" TEXT"
        ]
    );
    assert_eq!(
        down,
        vec![
            "ALTER TABLE \"users\" DROP COLUMN \"nickname\"",
            "ALTER TABLE \"users\" ADD COLUMN \"legacy\" TEXT"
        ]
    );

    let mut pg_previous = previous.clone();
    pg_previous.driver = "postgres".to_owned();
    pg_previous.models[0].fields[0] = field("id", "\"id\" BIGINT PRIMARY KEY", false, false);
    pg_previous.models[0].fields[1] = field("legacy", "\"legacy\" TEXT", true, false);
    let pg_current = SchemaSnapshot {
        format_version: 1,
        driver: "postgres".to_owned(),
        models: vec![model(
            "users",
            vec![
                field("id", "\"id\" BIGINT PRIMARY KEY", false, false),
                field("legacy", "\"legacy\" BIGINT", true, false),
            ],
        )],
    };
    let (up, down) = migration::diff_schema(Some(&pg_previous), &pg_current).unwrap();
    assert_eq!(
        up,
        vec!["ALTER TABLE \"users\" ALTER COLUMN \"legacy\" TYPE BIGINT USING \"legacy\"::BIGINT"]
    );
    assert_eq!(
        down,
        vec!["ALTER TABLE \"users\" ALTER COLUMN \"legacy\" TYPE TEXT USING \"legacy\"::TEXT"]
    );

    let mut sqlite_previous = pg_previous.clone();
    sqlite_previous.driver = "sqlite".to_owned();
    sqlite_previous.models[0].fields[0] = field("id", "\"id\" INTEGER PRIMARY KEY", false, false);
    let mut sqlite_type_change = sqlite_previous.clone();
    sqlite_type_change.models[0].fields[1] = field("legacy", "\"legacy\" BIGINT", true, false);
    assert!(migration::diff_schema(Some(&sqlite_previous), &sqlite_type_change).is_err());

    let required = schema(vec![model(
        "users",
        vec![
            previous.models[0].fields[0].clone(),
            field("email", "\"email\" TEXT NOT NULL", false, false),
        ],
    )]);
    assert!(migration::diff_schema(Some(&previous), &required).is_err());
    let unique = schema(vec![model(
        "users",
        vec![
            previous.models[0].fields[0].clone(),
            field("email", "\"email\" TEXT UNIQUE", true, true),
        ],
    )]);
    assert!(migration::diff_schema(Some(&previous), &unique).is_err());
}

#[test]
fn rejects_unknown_or_changed_schema_snapshot_formats_and_drivers() {
    let mut invalid = schema(Vec::new());
    invalid.format_version = 2;
    assert!(matches!(
        migration::create_schema_migration(temp_dir("snapshot-version"), "initial", &invalid),
        Err(Error::Config(_))
    ));

    let mut postgres = schema(Vec::new());
    postgres.driver = "mysql".to_owned();
    assert!(migration::diff_schema(None, &postgres).is_err());
    postgres.driver = "postgres".to_owned();
    let sqlite = schema(Vec::new());
    assert!(migration::diff_schema(Some(&sqlite), &postgres).is_err());
}

#[test]
fn writes_schema_snapshot_and_up_down_migrations() {
    let root = temp_dir("schema-diff");
    let directory = root.join("migrations");
    let initial = schema(vec![model(
        "users",
        vec![field("id", "\"id\" INTEGER PRIMARY KEY", false, false)],
    )]);
    assert!(migration::create_schema_migration(&directory, "initial", &initial).unwrap());
    assert!(!migration::create_schema_migration(&directory, "unchanged", &initial).unwrap());
    let snapshot: SchemaSnapshot =
        serde_json::from_slice(&fs::read(directory.join("schema.json")).unwrap()).unwrap();
    assert_eq!(snapshot, initial);

    let updated = schema(vec![model(
        "users",
        vec![
            field("id", "\"id\" INTEGER PRIMARY KEY", false, false),
            field("nickname", "\"nickname\" TEXT", true, false),
        ],
    )]);
    assert!(migration::create_schema_migration(&directory, "add_nickname", &updated).unwrap());
    let files = fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    let up_sql = files
        .iter()
        .filter(|path| path.to_string_lossy().ends_with(".up.sql"))
        .map(|path| fs::read_to_string(path).unwrap())
        .collect::<Vec<_>>();
    assert!(up_sql.iter().any(|sql| sql.contains("CREATE TABLE")));
    assert!(
        up_sql
            .iter()
            .any(|sql| sql.contains("ALTER TABLE \"users\" ADD COLUMN \"nickname\""))
    );
    assert_eq!(
        files
            .iter()
            .filter(|path| path.to_string_lossy().ends_with(".up.sql"))
            .count(),
        2
    );
    assert_eq!(
        files
            .iter()
            .filter(|path| path.to_string_lossy().ends_with(".down.sql"))
            .count(),
        2
    );
    cleanup(&root);
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn applies_ordered_migration_files_once_and_rolls_back_failed_sql() {
    let root = temp_dir("migration-runner");
    let directory = root.join("migrations");
    fs::create_dir_all(&directory).unwrap();
    fs::write(
        directory.join("0002_create_second.up.sql"),
        "CREATE TABLE migration_second (id INTEGER PRIMARY KEY);",
    )
    .unwrap();
    fs::write(
        directory.join("0001_create_first.up.sql"),
        "CREATE TABLE migration_first (id INTEGER PRIMARY KEY);",
    )
    .unwrap();

    let orm = Orm::connect("sqlite::memory:").await.unwrap();
    let first = migration::apply_migrations(&orm, &directory).await.unwrap();
    assert_eq!(
        first,
        vec![
            ("0001".to_owned(), "create first".to_owned()),
            ("0002".to_owned(), "create second".to_owned())
        ]
    );
    assert!(
        migration::apply_migrations(&orm, &directory)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(orm.migration_status().await.unwrap().len(), 2);

    fs::write(
        directory.join("0003_fail.up.sql"),
        "CREATE TABLE rolled_back (id INTEGER PRIMARY KEY); INVALID SQL;",
    )
    .unwrap();
    assert!(migration::apply_migrations(&orm, &directory).await.is_err());
    let table_count: (i64,) = orm
        .query_as("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?")
        .bind("rolled_back")
        .fetch_one()
        .await
        .unwrap();
    assert_eq!(table_count.0, 0);
    assert_eq!(orm.migration_status().await.unwrap().len(), 2);
    cleanup(&root);
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn generated_add_and_drop_column_migrations_apply_and_rollback()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_dir("generated-migration");
    let directory = root.join("migrations");
    let initial = schema(vec![model(
        "generated_probe",
        vec![
            field("id", "\"id\" INTEGER PRIMARY KEY", false, false),
            field("legacy", "\"legacy\" TEXT", true, false),
        ],
    )]);
    assert!(migration::create_schema_migration(
        &directory, "initial", &initial
    )?);
    let orm = Orm::connect("sqlite::memory:").await?;
    assert_eq!(
        migration::apply_migrations(&orm, &directory).await?.len(),
        1
    );
    orm.query("INSERT INTO generated_probe (id, legacy) VALUES (?, ?)")
        .bind(1_i64)
        .bind("preserved on rollback")
        .execute()
        .await?;

    let updated = schema(vec![model(
        "generated_probe",
        vec![
            field("id", "\"id\" INTEGER PRIMARY KEY", false, false),
            field("added", "\"added\" TEXT", true, false),
        ],
    )]);
    assert!(migration::create_schema_migration(
        &directory,
        "add_and_drop",
        &updated
    )?);
    let up_path = fs::read_dir(&directory)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .find(|path| path.to_string_lossy().ends_with("_add_and_drop.up.sql"))
        .expect("generated up migration");
    let up_sql = fs::read_to_string(&up_path)?;
    assert_eq!(
        migration::split_sql(&up_sql),
        vec![
            "ALTER TABLE \"generated_probe\" DROP COLUMN \"legacy\"",
            "ALTER TABLE \"generated_probe\" ADD COLUMN \"added\" TEXT"
        ]
    );
    assert_eq!(
        migration::apply_migrations(&orm, &directory).await?.len(),
        1
    );
    let added: (i64,) = orm
        .query_as("SELECT COUNT(*) FROM pragma_table_info('generated_probe') WHERE name = ?")
        .bind("added")
        .fetch_one()
        .await?;
    let removed: (i64,) = orm
        .query_as("SELECT COUNT(*) FROM pragma_table_info('generated_probe') WHERE name = ?")
        .bind("legacy")
        .fetch_one()
        .await?;
    assert_eq!(added.0, 1);
    assert_eq!(removed.0, 0);

    let version = up_path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.split('_').next())
        .expect("migration version");
    let down_path = up_path.with_file_name(
        up_path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("migration filename")
            .replace(".up.sql", ".down.sql"),
    );
    let down = fs::read_to_string(down_path)?;
    let down = migration::split_sql(&down);
    assert_eq!(
        down,
        vec![
            "ALTER TABLE \"generated_probe\" DROP COLUMN \"added\"",
            "ALTER TABLE \"generated_probe\" ADD COLUMN \"legacy\" TEXT"
        ]
    );
    assert!(orm.rollback(version, &down).await?);
    let restored: (Option<String>,) = orm
        .query_as("SELECT legacy FROM generated_probe WHERE id = ?")
        .bind(1_i64)
        .fetch_one()
        .await?;
    assert_eq!(restored.0, None);
    cleanup(&root);
    Ok(())
}
