use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{Dialect, Error, Migration, Orm, OrmDatabase, Result, SchemaSnapshot, Statement};

pub(crate) const POSTGRES_DROP_PUBLIC_OBJECTS: &str = r#"
DO $$
DECLARE r RECORD;
BEGIN
    FOR r IN SELECT matviewname FROM pg_matviews WHERE schemaname = 'public' LOOP
        EXECUTE format('DROP MATERIALIZED VIEW IF EXISTS public.%I CASCADE', r.matviewname);
    END LOOP;
    FOR r IN SELECT viewname FROM pg_views WHERE schemaname = 'public' LOOP
        EXECUTE format('DROP VIEW IF EXISTS public.%I CASCADE', r.viewname);
    END LOOP;
    FOR r IN SELECT tablename FROM pg_tables WHERE schemaname = 'public' LOOP
        EXECUTE format('DROP TABLE IF EXISTS public.%I CASCADE', r.tablename);
    END LOOP;
    FOR r IN SELECT sequencename FROM pg_sequences WHERE schemaname = 'public' LOOP
        EXECUTE format('DROP SEQUENCE IF EXISTS public.%I CASCADE', r.sequencename);
    END LOOP;
    FOR r IN SELECT p.proname || '(' || pg_get_function_identity_arguments(p.oid) || ')' AS sig
             FROM pg_proc p
             JOIN pg_namespace n ON n.oid = p.pronamespace
             WHERE n.nspname = 'public'
               AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = p.oid AND d.deptype = 'e') LOOP
        EXECUTE format('DROP FUNCTION IF EXISTS public.%s CASCADE', r.sig);
    END LOOP;
    FOR r IN SELECT t.typname
             FROM pg_type t
             JOIN pg_namespace n ON n.oid = t.typnamespace
             WHERE n.nspname = 'public'
               AND t.typtype IN ('e', 'c')
               AND NOT EXISTS (SELECT 1 FROM pg_class c WHERE c.oid = t.typrelid AND c.relkind = 'r')
               AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = t.oid AND d.deptype = 'e') LOOP
        EXECUTE format('DROP TYPE IF EXISTS public.%I CASCADE', r.typname);
    END LOOP;
END $$;
"#;

struct MigrationFile {
    version: String,
    name: String,
    up_path: PathBuf,
}

pub fn create_schema_migration<DB: OrmDatabase>(
    directory: impl AsRef<Path>,
    name: &str,
    current: &SchemaSnapshot,
) -> Result<bool> {
    if current.format_version != 1 {
        return Err(Error::Config(format!(
            "unsupported schema snapshot version {}",
            current.format_version
        )));
    }

    let directory = directory.as_ref();
    let previous_path = directory.join("schema.json");
    let previous = if previous_path.exists() {
        Some(
            serde_json::from_slice::<SchemaSnapshot>(&fs::read(&previous_path)?)
                .map_err(|error| Error::Config(format!("invalid schema snapshot: {error}")))?,
        )
    } else {
        None
    };
    let (up, down) = diff_schema::<DB>(previous.as_ref(), current)?;
    if up.is_empty() {
        return Ok(false);
    }

    let normalized = normalize_name(name)?;
    let version = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| Error::Config(format!("system clock error: {error}")))?
        .as_nanos();
    fs::create_dir_all(directory)?;
    let stem = format!("{version}_{normalized}");
    let up_path = directory.join(format!("{stem}.up.sql"));
    let down_path = directory.join(format!("{stem}.down.sql"));
    if up_path.exists() || down_path.exists() {
        return Err(Error::Config(format!("migration `{stem}` already exists")));
    }

    fs::write(&up_path, format!("{};\n", up.join(";\n")))?;
    if let Err(error) = fs::write(&down_path, format!("{};\n", down.join(";\n"))) {
        let _ = fs::remove_file(&up_path);
        return Err(error.into());
    }
    let schema = serde_json::to_vec_pretty(current)
        .map_err(|error| Error::Query(format!("could not serialize schema snapshot: {error}")))?;
    if let Err(error) = fs::write(&previous_path, schema) {
        let _ = fs::remove_file(&up_path);
        let _ = fs::remove_file(&down_path);
        return Err(error.into());
    }

    println!("created {} and {}", up_path.display(), down_path.display());
    Ok(true)
}

pub async fn apply_migrations<DB: OrmDatabase>(
    orm: &Orm<DB>,
    directory: impl AsRef<Path>,
) -> Result<Vec<(String, String)>>
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB> + sqlx::IntoArguments<DB>,
    for<'c> &'c mut DB::Connection: sqlx::Executor<'c, Database = DB>,
{
    let migrations = read_migrations(directory.as_ref())?;
    let applied = orm
        .migration_status()
        .await?
        .into_iter()
        .map(|migration| migration.version)
        .collect::<HashSet<_>>();
    let mut completed = Vec::new();

    for migration in migrations {
        if applied.contains(&migration.version) {
            continue;
        }
        let source = fs::read_to_string(&migration.up_path)?;
        let statements = split_sql(&source);
        orm.migrate(&[Migration {
            version: &migration.version,
            name: &migration.name,
            up: &statements,
        }])
        .await?;
        completed.push((migration.version, migration.name));
    }

    Ok(completed)
}

pub async fn migrate_schema<DB: OrmDatabase>(orm: &Orm<DB>) -> Result<usize>
where
    DB::SqlxArguments: sqlx::Arguments<Database = DB> + sqlx::IntoArguments<DB>,
    for<'c> &'c mut DB::Connection: sqlx::Executor<'c, Database = DB>,
{
    let current = orm.schema_snapshot()?;
    let serialized = serde_json::to_string(&current)
        .map_err(|error| Error::Query(format!("could not serialize schema snapshot: {error}")))?;
    orm.migration_status().await?;
    let state_table = if orm.dialect().name() == "mysql" {
        "CREATE TABLE IF NOT EXISTS `_afastorm_schema_state` (
            `id` VARCHAR(255) PRIMARY KEY,
            `snapshot` JSON NOT NULL
        )"
    } else {
        "CREATE TABLE IF NOT EXISTS _afastorm_schema_state (
            id TEXT PRIMARY KEY,
            snapshot TEXT NOT NULL
        )"
    };
    orm.execute(&Statement::from_sql(
        orm.dialect(),
        state_table,
        Vec::new(),
    )?)
    .await?;

    let select = Statement::from_sql(
        orm.dialect(),
        "SELECT snapshot FROM _afastorm_schema_state WHERE id = ?",
        vec![DB::string_parameter("current".to_owned())],
    )?;
    let previous = orm
        .fetch_rows(&select)
        .await?
        .first()
        .map(|row| DB::decode_string(row, 0))
        .transpose()?
        .map(|snapshot| {
            serde_json::from_str::<SchemaSnapshot>(&snapshot)
                .map_err(|error| Error::Config(format!("invalid stored schema snapshot: {error}")))
        })
        .transpose()?;

    let up = if let Some(previous) = &previous {
        diff_schema::<DB>(Some(previous), &current)?.0
    } else {
        orm.schema_statements()?
            .into_iter()
            .map(|statement| statement.sql)
            .collect()
    };
    if up.is_empty() && previous.is_some() {
        return Ok(0);
    }

    let mut transaction = orm.begin().await?;
    for sql in &up {
        let statement = Statement::from_sql(
            transaction.dialect(),
            sql,
            Vec::<crate::BindValue<DB>>::new(),
        )?;
        transaction.execute(&statement).await?;
    }
    let delete = Statement::from_sql(
        transaction.dialect(),
        "DELETE FROM _afastorm_schema_state WHERE id = ?",
        vec![DB::string_parameter("current".to_owned())],
    )?;
    transaction.execute(&delete).await?;
    let insert = Statement::from_sql(
        transaction.dialect(),
        "INSERT INTO _afastorm_schema_state (id, snapshot) VALUES (?, ?)",
        vec![
            DB::string_parameter("current".to_owned()),
            DB::string_parameter(serialized.clone()),
        ],
    )?;
    transaction.execute(&insert).await?;

    let version = schema_version(&serialized);
    let existing_version = Statement::from_sql(
        transaction.dialect(),
        "SELECT version FROM _afastorm_migrations WHERE version = ?",
        vec![DB::string_parameter(version.clone())],
    )?;
    if transaction.fetch_rows(&existing_version).await?.is_empty() {
        let record = Statement::from_sql(
            transaction.dialect(),
            "INSERT INTO _afastorm_migrations (version, name) VALUES (?, ?)",
            vec![
                DB::string_parameter(version),
                DB::string_parameter("model_schema".to_owned()),
            ],
        )?;
        transaction.execute(&record).await?;
    }
    transaction.commit().await?;
    Ok(up.len())
}

fn schema_version(serialized: &str) -> String {
    let hash = serialized
        .bytes()
        .fold(0xcbf29ce484222325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    format!("schema-{hash:016x}")
}

pub fn diff_schema<DB: OrmDatabase>(
    previous: Option<&SchemaSnapshot>,
    current: &SchemaSnapshot,
) -> Result<(Vec<String>, Vec<String>)> {
    let database = DB::dialect();
    let dialect: &dyn Dialect = &database;
    if current.driver != dialect.name() {
        return Err(Error::Config(format!(
            "schema snapshot driver `{}` does not match the compile-time database `{}`",
            current.driver,
            dialect.name()
        )));
    }
    if previous.is_some_and(|snapshot| snapshot.driver != current.driver) {
        return Err(Error::Config(
            "schema snapshot driver changed; use a separate migration history".to_owned(),
        ));
    }

    let previous_indexes = previous
        .map(|snapshot| &snapshot.indexes[..])
        .unwrap_or_default();
    let previous = previous
        .map(|snapshot| &snapshot.models[..])
        .unwrap_or_default();
    for model in previous {
        if !current
            .models
            .iter()
            .any(|current| current.table_name == model.table_name)
        {
            return Err(Error::Config(format!(
                "removing table `{}` requires a reviewed manual migration",
                model.table_name
            )));
        }
    }
    let mut up = Vec::new();
    let mut down = Vec::new();
    for model in &current.models {
        let Some(old_model) = previous
            .iter()
            .find(|old_model| old_model.table_name == model.table_name)
        else {
            up.push(model.create_sql.clone());
            down.push(format!(
                "DROP TABLE {}",
                dialect.quote_identifier(&model.table_name)?
            ));
            continue;
        };
        for old_field in &old_model.fields {
            match model
                .fields
                .iter()
                .find(|field| field.column_name == old_field.column_name)
            {
                Some(field) if field.definition == old_field.definition => {}
                Some(field) => {
                    let (old_type, old_constraints) = column_type(old_field)?;
                    let (new_type, new_constraints) = column_type(field)?;
                    if old_type != new_type {
                        if current.driver == "mysql"
                            && old_constraints == new_constraints
                            && !old_field.unique
                            && !field.unique
                            && !old_constraints.contains("UNIQUE")
                            && !new_constraints.contains("UNIQUE")
                        {
                            let table = dialect.quote_identifier(&model.table_name)?;
                            up.push(format!(
                                "ALTER TABLE {table} MODIFY COLUMN {}",
                                field.definition
                            ));
                            down.push(format!(
                                "ALTER TABLE {table} MODIFY COLUMN {}",
                                old_field.definition
                            ));
                            continue;
                        }
                        if current.driver != "postgres"
                            || old_constraints != new_constraints
                            || old_field.unique
                            || field.unique
                            || old_constraints.contains("PRIMARY KEY")
                            || old_constraints.contains("UNIQUE")
                        {
                            return Err(Error::Config(format!(
                                "changing column `{}.{}` requires a reviewed manual migration",
                                model.table_name, old_field.column_name
                            )));
                        }
                        let table = dialect.quote_identifier(&model.table_name)?;
                        let column = dialect.quote_identifier(&old_field.column_name)?;
                        up.push(format!(
                            "ALTER TABLE {table} ALTER COLUMN {column} TYPE {new_type} USING {column}::{new_type}"
                        ));
                        down.push(format!(
                            "ALTER TABLE {table} ALTER COLUMN {column} TYPE {old_type} USING {column}::{old_type}"
                        ));
                        continue;
                    }
                    return Err(Error::Config(format!(
                        "changing column `{}.{}` requires a reviewed manual migration",
                        model.table_name, old_field.column_name
                    )));
                }
                None => {
                    let (_, constraints) = column_type(old_field)?;
                    if !old_field.nullable || old_field.unique || !constraints.is_empty() {
                        return Err(Error::Config(format!(
                            "removing column `{}.{}` requires a reviewed manual migration",
                            model.table_name, old_field.column_name
                        )));
                    }
                    let table = dialect.quote_identifier(&model.table_name)?;
                    let column = dialect.quote_identifier(&old_field.column_name)?;
                    up.push(format!("ALTER TABLE {table} DROP COLUMN {column}"));
                    down.push(format!(
                        "ALTER TABLE {table} ADD COLUMN {}",
                        old_field.definition
                    ));
                }
            }
        }
        for field in &model.fields {
            if old_model
                .fields
                .iter()
                .any(|old| old.column_name == field.column_name)
            {
                continue;
            }
            if !field.nullable {
                return Err(Error::Config(format!(
                    "adding non-null column `{}.{}` requires a default/backfill migration",
                    model.table_name, field.column_name
                )));
            }
            if field.unique {
                return Err(Error::Config(format!(
                    "adding unique column `{}.{}` requires a reviewed manual migration",
                    model.table_name, field.column_name
                )));
            }
            let table = dialect.quote_identifier(&model.table_name)?;
            let column = dialect.quote_identifier(&field.column_name)?;
            up.push(format!(
                "ALTER TABLE {table} ADD COLUMN {}",
                field.definition
            ));
            down.push(format!("ALTER TABLE {table} DROP COLUMN {column}"));
        }
    }
    for old_model in previous {
        if !current
            .models
            .iter()
            .any(|model| model.table_name == old_model.table_name)
        {
            return Err(Error::Config(format!(
                "removing table `{}` requires a reviewed manual migration",
                old_model.table_name
            )));
        }
    }
    for index in &current.indexes {
        match previous_indexes.iter().find(|old| old.name == index.name) {
            Some(old) if old.create_sql == index.create_sql => {}
            Some(old) => {
                up.push(old.drop_sql.clone());
                up.push(index.create_sql.clone());
                down.push(index.drop_sql.clone());
                down.push(old.create_sql.clone());
            }
            None => {
                up.push(index.create_sql.clone());
                down.push(index.drop_sql.clone());
            }
        }
    }
    for old in previous_indexes {
        if !current.indexes.iter().any(|index| index.name == old.name) {
            up.push(old.drop_sql.clone());
            down.push(old.create_sql.clone());
        }
    }
    down.reverse();
    Ok((up, down))
}

fn column_type(field: &crate::SchemaField) -> Result<(String, String)> {
    let definition = field.definition.trim();
    let quoted_name = if let Some(rest) = definition.strip_prefix('"') {
        rest.split_once('"')
    } else if let Some(rest) = definition.strip_prefix('`') {
        rest.split_once('`')
    } else {
        None
    }
    .ok_or_else(|| {
        Error::Config(format!(
            "unsupported column definition for `{}`",
            field.column_name
        ))
    })?;
    if quoted_name.0 != field.column_name {
        return Err(Error::Config(format!(
            "column definition name does not match `{}`",
            field.column_name
        )));
    }

    let remainder = quoted_name.1.trim();
    let first_end = remainder
        .find(char::is_whitespace)
        .unwrap_or(remainder.len());
    let first = &remainder[..first_end];
    let (column_type, consumed) = if first.eq_ignore_ascii_case("DOUBLE") {
        let rest = remainder[first_end..].trim_start();
        let second_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if !rest[..second_end].eq_ignore_ascii_case("PRECISION") {
            return Err(Error::Config(format!(
                "unsupported column type in `{}`",
                field.column_name
            )));
        }
        (
            "DOUBLE PRECISION".to_owned(),
            remainder.len() - rest.len() + second_end,
        )
    } else {
        let canonical_name = first
            .to_ascii_uppercase()
            .split_once('(')
            .map(|(base, _)| base.to_owned())
            .unwrap_or_else(|| first.to_ascii_uppercase());
        let canonical = match canonical_name.as_str() {
            "INTEGER" | "REAL" | "TEXT" | "BOOLEAN" | "BIGINT" | "JSONB" | "TINYINT"
            | "SMALLINT" | "INT" | "FLOAT" | "DOUBLE" | "BLOB" | "CHAR" | "VARCHAR" | "JSON"
            | "DATE" | "TIME" | "DATETIME" | "TIMESTAMP" | "DECIMAL" => first.to_ascii_uppercase(),
            _ => {
                return Err(Error::Config(format!(
                    "unsupported column type in `{}`",
                    field.column_name
                )));
            }
        };
        (canonical, first_end)
    };
    Ok((
        column_type,
        remainder[consumed..].trim().to_ascii_uppercase(),
    ))
}

fn read_migrations(directory: &Path) -> Result<Vec<MigrationFile>> {
    let mut files = Vec::new();
    collect_migration_files(directory, &mut files)?;
    files.sort();
    let mut migrations = Vec::new();
    let mut versions = HashSet::new();

    for up_path in files {
        let Some(filename) = up_path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !filename.ends_with(".up.sql") {
            continue;
        }
        let stem = filename
            .strip_suffix(".up.sql")
            .ok_or_else(|| Error::Config("invalid migration filename".to_owned()))?;
        let (version, name) = stem.split_once('_').ok_or_else(|| {
            Error::Config("migration filename must be <version>_<name>.up.sql".to_owned())
        })?;
        if version.is_empty() || name.is_empty() {
            return Err(Error::Config(
                "migration filename must contain a version and name".to_owned(),
            ));
        }
        if !versions.insert(version.to_owned()) {
            return Err(Error::Config(format!(
                "duplicate migration version `{version}`"
            )));
        }
        migrations.push(MigrationFile {
            version: version.to_owned(),
            name: name.replace('_', " "),
            up_path,
        });
    }
    migrations.sort_by(|left, right| {
        match (left.version.parse::<u128>(), right.version.parse::<u128>()) {
            (Ok(left), Ok(right)) => left.cmp(&right),
            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
            (Err(_), Err(_)) => left.version.cmp(&right.version),
        }
    });
    Ok(migrations)
}

fn collect_migration_files(directory: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_migration_files(&path, files)?;
        } else if file_type.is_file() {
            files.push(path);
        }
    }
    Ok(())
}

fn normalize_name(name: &str) -> Result<String> {
    let normalized = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_owned();
    if normalized.is_empty() {
        return Err(Error::Config(
            "migration name must contain an ASCII letter or digit".to_owned(),
        ));
    }
    Ok(normalized)
}

pub fn split_sql(source: &str) -> Vec<&str> {
    crate::sql_script::split_sql(source)
}
