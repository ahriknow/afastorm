use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use afastorm::{Orm, SchemaSnapshot, migration};

struct MigrationFile {
    version: String,
    name: String,
    down_path: PathBuf,
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("afastorm: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let mut database_url = env::var("DATABASE_URL").ok();
    let mut directory = PathBuf::from("migrations");
    let mut schema_path = None;
    let mut command = None;
    let mut positional = Vec::new();
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--database-url" => {
                database_url = Some(args.next().ok_or("--database-url requires a URL")?);
            }
            "--dir" => {
                directory = args.next().ok_or("--dir requires a path")?.into();
            }
            "--schema" => {
                schema_path = Some(PathBuf::from(
                    args.next().ok_or("--schema requires a path")?,
                ));
            }
            "--config" => {
                return Err("--config is not supported; use --database-url or DATABASE_URL".into());
            }
            "--help" | "-h" => {
                print_help();
                return Ok(());
            }
            _ if command.is_none() => command = Some(argument),
            _ => positional.push(argument),
        }
    }

    match command.as_deref() {
        Some("makemigrations") => {
            let name = positional.first().ok_or("makemigrations requires a name")?;
            if let Some(schema_path) = schema_path {
                create_schema_migration(&directory, name, &schema_path)?;
            } else {
                create_migration_files(&directory, name)?;
            }
        }
        Some("migrate") => {
            let database_url = database_url
                .as_deref()
                .ok_or("--database-url or DATABASE_URL is required")?;
            migrate(database_url, &directory).await?;
        }
        Some("status") => {
            let database_url = database_url
                .as_deref()
                .ok_or("--database-url or DATABASE_URL is required")?;
            status(database_url).await?;
        }
        Some("rollback") => {
            let version = positional.first().ok_or("rollback requires a version")?;
            let database_url = database_url
                .as_deref()
                .ok_or("--database-url or DATABASE_URL is required")?;
            let migration = read_migrations(&directory)?
                .into_iter()
                .find(|migration| migration.version == *version)
                .ok_or("migration version not found")?;
            let source = fs::read_to_string(&migration.down_path)?;
            let statements = migration::split_sql(&source);
            rollback(database_url, version, &migration.name, &statements).await?;
        }
        _ => {
            print_help();
            return Err("unknown command".into());
        }
    }
    Ok(())
}

fn read_migrations(directory: &Path) -> Result<Vec<MigrationFile>, Box<dyn Error>> {
    let mut files = Vec::new();
    collect_migration_files(directory, &mut files)?;
    files.sort();
    let mut migrations = Vec::new();
    let mut versions = std::collections::HashSet::new();
    for up_path in files {
        let Some(filename) = up_path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !filename.ends_with(".up.sql") {
            continue;
        }
        let stem = filename
            .strip_suffix(".up.sql")
            .ok_or("invalid migration filename")?;
        let (version, name) = stem
            .split_once('_')
            .ok_or("migration filename must be <version>_<name>.up.sql")?;
        if version.is_empty() || name.is_empty() {
            return Err("migration filename must contain a version and name".into());
        }
        if !versions.insert(version.to_owned()) {
            return Err(format!("duplicate migration version `{version}`").into());
        }
        let down_path = up_path.with_file_name(format!("{stem}.down.sql"));
        migrations.push(MigrationFile {
            version: version.to_owned(),
            name: name.replace('_', " "),
            down_path,
        });
    }
    Ok(migrations)
}

fn collect_migration_files(
    directory: &Path,
    files: &mut Vec<PathBuf>,
) -> Result<(), Box<dyn Error>> {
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

fn create_migration_files(directory: &Path, name: &str) -> Result<(), Box<dyn Error>> {
    let normalized = normalize_name(name)?;
    let version = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    fs::create_dir_all(directory)?;
    let stem = format!("{version}_{normalized}");
    let up_path = directory.join(format!("{stem}.up.sql"));
    let down_path = directory.join(format!("{stem}.down.sql"));
    if up_path.exists() || down_path.exists() {
        return Err(format!("migration `{stem}` already exists").into());
    }
    fs::write(&up_path, "-- Write the forward migration SQL here.\n")?;
    if let Err(error) = fs::write(&down_path, "-- Write the rollback SQL here.\n") {
        let _ = fs::remove_file(&up_path);
        return Err(error.into());
    }
    println!("created {} and {}", up_path.display(), down_path.display());
    Ok(())
}

fn create_schema_migration(
    directory: &Path,
    name: &str,
    current_schema_path: &Path,
) -> Result<(), Box<dyn Error>> {
    let current: SchemaSnapshot = serde_json::from_slice(&fs::read(current_schema_path)?)?;
    match current.driver.as_str() {
        #[cfg(feature = "sqlite")]
        "sqlite" => {
            if !migration::create_schema_migration::<sqlx::Sqlite>(directory, name, &current)? {
                println!("no schema changes found");
            }
        }
        #[cfg(feature = "postgres")]
        "postgres" => {
            if !migration::create_schema_migration::<sqlx::Postgres>(directory, name, &current)? {
                println!("no schema changes found");
            }
        }
        #[cfg(feature = "mysql")]
        "mysql" => {
            if !migration::create_schema_migration::<sqlx::MySql>(directory, name, &current)? {
                println!("no schema changes found");
            }
        }
        driver => return Err(format!("unsupported or disabled schema driver `{driver}`").into()),
    }
    Ok(())
}

async fn migrate(database_url: &str, directory: &Path) -> Result<(), Box<dyn Error>> {
    if database_url.starts_with("sqlite://") {
        #[cfg(feature = "sqlite")]
        {
            let orm = Orm::<sqlx::Sqlite>::connect(database_url).await?;
            for (version, name) in migration::apply_migrations(&orm, directory).await? {
                println!("applied {version} {name}");
            }
            return Ok(());
        }
        #[cfg(not(feature = "sqlite"))]
        return Err("SQLite support is not enabled in this afastorm binary".into());
    }
    if database_url.starts_with("postgres://") || database_url.starts_with("postgresql://") {
        #[cfg(feature = "postgres")]
        {
            let orm = Orm::<sqlx::Postgres>::connect(database_url).await?;
            for (version, name) in migration::apply_migrations(&orm, directory).await? {
                println!("applied {version} {name}");
            }
            return Ok(());
        }
        #[cfg(not(feature = "postgres"))]
        return Err("PostgreSQL support is not enabled in this afastorm binary".into());
    }
    if database_url.starts_with("mysql://") {
        #[cfg(feature = "mysql")]
        {
            let orm = Orm::<sqlx::MySql>::connect(database_url).await?;
            for (version, name) in migration::apply_migrations(&orm, directory).await? {
                println!("applied {version} {name}");
            }
            return Ok(());
        }
        #[cfg(not(feature = "mysql"))]
        return Err("MySQL support is not enabled in this afastorm binary".into());
    }
    Err("unsupported database URL; use sqlite://, postgres://, postgresql://, or mysql://".into())
}

async fn status(database_url: &str) -> Result<(), Box<dyn Error>> {
    if database_url.starts_with("sqlite://") {
        #[cfg(feature = "sqlite")]
        {
            let orm = Orm::<sqlx::Sqlite>::connect(database_url).await?;
            print_status(orm.migration_status().await?);
            return Ok(());
        }
        #[cfg(not(feature = "sqlite"))]
        return Err("SQLite support is not enabled in this afastorm binary".into());
    }
    if database_url.starts_with("postgres://") || database_url.starts_with("postgresql://") {
        #[cfg(feature = "postgres")]
        {
            let orm = Orm::<sqlx::Postgres>::connect(database_url).await?;
            print_status(orm.migration_status().await?);
            return Ok(());
        }
        #[cfg(not(feature = "postgres"))]
        return Err("PostgreSQL support is not enabled in this afastorm binary".into());
    }
    if database_url.starts_with("mysql://") {
        #[cfg(feature = "mysql")]
        {
            let orm = Orm::<sqlx::MySql>::connect(database_url).await?;
            print_status(orm.migration_status().await?);
            return Ok(());
        }
        #[cfg(not(feature = "mysql"))]
        return Err("MySQL support is not enabled in this afastorm binary".into());
    }
    Err("unsupported database URL; use sqlite://, postgres://, postgresql://, or mysql://".into())
}

fn print_status(migrations: Vec<afastorm::AppliedMigration>) {
    for migration in migrations {
        println!(
            "{} {} {}",
            migration.version, migration.applied_at, migration.name
        );
    }
}

async fn rollback(
    database_url: &str,
    version: &str,
    name: &str,
    statements: &[&str],
) -> Result<(), Box<dyn Error>> {
    if database_url.starts_with("sqlite://") {
        #[cfg(feature = "sqlite")]
        {
            let orm = Orm::<sqlx::Sqlite>::connect(database_url).await?;
            print_rollback(orm.rollback(version, statements).await?, version, name);
            return Ok(());
        }
        #[cfg(not(feature = "sqlite"))]
        return Err("SQLite support is not enabled in this afastorm binary".into());
    }
    if database_url.starts_with("postgres://") || database_url.starts_with("postgresql://") {
        #[cfg(feature = "postgres")]
        {
            let orm = Orm::<sqlx::Postgres>::connect(database_url).await?;
            print_rollback(orm.rollback(version, statements).await?, version, name);
            return Ok(());
        }
        #[cfg(not(feature = "postgres"))]
        return Err("PostgreSQL support is not enabled in this afastorm binary".into());
    }
    if database_url.starts_with("mysql://") {
        #[cfg(feature = "mysql")]
        {
            let orm = Orm::<sqlx::MySql>::connect(database_url).await?;
            print_rollback(orm.rollback(version, statements).await?, version, name);
            return Ok(());
        }
        #[cfg(not(feature = "mysql"))]
        return Err("MySQL support is not enabled in this afastorm binary".into());
    }
    Err("unsupported database URL; use sqlite://, postgres://, postgresql://, or mysql://".into())
}

fn print_rollback(rolled_back: bool, version: &str, name: &str) {
    if rolled_back {
        println!("rolled back {version} {name}");
    } else {
        println!("migration {version} is not applied");
    }
}

fn normalize_name(name: &str) -> Result<String, Box<dyn Error>> {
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
        return Err("migration name must contain an ASCII letter or digit".into());
    }
    Ok(normalized)
}

fn print_help() {
    println!(
        "afastorm [--database-url URL] [--dir migrations] <command>\n\
         \n\
         Set DATABASE_URL instead of passing --database-url.\n\
         Database URL schemes: sqlite://, postgres://, postgresql://, mysql://.\n\
         Commands:\n\
           makemigrations <name>  Create up/down SQL migration files\n\
           migrate                Apply unapplied migrations\n\
           status                 List applied migrations\n\
           rollback <version>     Roll back one migration"
    );
}
