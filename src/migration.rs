use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    Dialect, Error, Migration, Orm, PostgresDialect, Result, SchemaSnapshot, SqliteDialect,
};

struct MigrationFile {
    version: String,
    name: String,
    up_path: PathBuf,
}

pub fn create_schema_migration(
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
    let (up, down) = diff_schema(previous.as_ref(), current)?;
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

pub async fn apply_migrations(
    orm: &Orm,
    directory: impl AsRef<Path>,
) -> Result<Vec<(String, String)>> {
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

pub fn diff_schema(
    previous: Option<&SchemaSnapshot>,
    current: &SchemaSnapshot,
) -> Result<(Vec<String>, Vec<String>)> {
    let dialect: &dyn Dialect = match current.driver.as_str() {
        "sqlite" => &SqliteDialect,
        "postgres" => &PostgresDialect,
        driver => {
            return Err(Error::Config(format!(
                "unsupported schema snapshot driver `{driver}`"
            )));
        }
    };
    if previous.is_some_and(|snapshot| snapshot.driver != current.driver) {
        return Err(Error::Config(
            "schema snapshot driver changed; use a separate migration history".to_owned(),
        ));
    }

    let previous = previous
        .map(|snapshot| &snapshot.models[..])
        .unwrap_or_default();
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
    down.reverse();
    Ok((up, down))
}

fn column_type(field: &crate::SchemaField) -> Result<(String, String)> {
    let definition = field.definition.trim();
    let quoted_name = definition
        .strip_prefix('"')
        .and_then(|rest| rest.split_once('"'))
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
        let canonical = match first.to_ascii_uppercase().as_str() {
            "INTEGER" | "REAL" | "TEXT" | "BOOLEAN" | "BIGINT" | "JSONB" => {
                first.to_ascii_uppercase()
            }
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
    let mut files = fs::read_dir(directory)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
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
    Ok(migrations)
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
    let bytes = source.as_bytes();
    let mut statements = Vec::new();
    let mut start = 0;
    let mut index = 0;
    let mut state = SqlState::Normal;
    while index < bytes.len() {
        let byte = bytes[index];
        match state {
            SqlState::Normal => match byte {
                b'\'' => state = SqlState::SingleQuoted,
                b'"' => state = SqlState::DoubleQuoted,
                b'-' if bytes.get(index + 1) == Some(&b'-') => {
                    state = SqlState::LineComment;
                    index += 1;
                }
                b'/' if bytes.get(index + 1) == Some(&b'*') => {
                    state = SqlState::BlockComment;
                    index += 1;
                }
                b';' => {
                    let statement = source[start..index].trim();
                    if !statement.is_empty() {
                        statements.push(statement);
                    }
                    start = index + 1;
                }
                _ => {}
            },
            SqlState::SingleQuoted if byte == b'\'' => {
                if bytes.get(index + 1) == Some(&b'\'') {
                    index += 1;
                } else {
                    state = SqlState::Normal;
                }
            }
            SqlState::DoubleQuoted if byte == b'"' => {
                if bytes.get(index + 1) == Some(&b'"') {
                    index += 1;
                } else {
                    state = SqlState::Normal;
                }
            }
            SqlState::LineComment if byte == b'\n' => state = SqlState::Normal,
            SqlState::BlockComment if byte == b'*' && bytes.get(index + 1) == Some(&b'/') => {
                state = SqlState::Normal;
                index += 1;
            }
            _ => {}
        }
        index += 1;
    }
    let statement = source[start..].trim();
    if !statement.is_empty() {
        statements.push(statement);
    }
    statements
}

#[derive(Clone, Copy)]
enum SqlState {
    Normal,
    SingleQuoted,
    DoubleQuoted,
    LineComment,
    BlockComment,
}
