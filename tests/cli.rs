#![cfg(feature = "migrate")]

use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

fn temp_dir() -> PathBuf {
    std::env::temp_dir().join(format!(
        "afastorm-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos()
    ))
}

fn run(args: &[&str], current_dir: &std::path::Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_afastorm"))
        .args(args)
        .current_dir(current_dir)
        .env_remove("DATABASE_URL")
        .output()
        .expect("run afastorm CLI")
}

#[test]
fn cli_creates_migration_templates_without_a_database_url() {
    let root = temp_dir();
    fs::create_dir_all(&root).unwrap();
    let directory = root.join("migrations");
    let output = run(
        &[
            "--dir",
            directory.to_str().unwrap(),
            "makemigrations",
            "Add User Profile",
        ],
        &root,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let files = fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    assert_eq!(files.len(), 2);
    assert!(
        files
            .iter()
            .any(|path| path.to_string_lossy().ends_with(".up.sql"))
    );
    assert!(
        files
            .iter()
            .any(|path| path.to_string_lossy().ends_with(".down.sql"))
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn database_commands_require_an_explicit_url_or_database_url_environment_variable() {
    let root = temp_dir();
    fs::create_dir_all(root.join("migrations")).unwrap();
    let output = run(&["status"], &root);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("--database-url or DATABASE_URL is required")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cli_does_not_accept_application_config_files() {
    let root = temp_dir();
    fs::create_dir_all(&root).unwrap();
    let output = run(&["--config", "config.toml", "status"], &root);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("--config is not supported; use --database-url or DATABASE_URL")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(all(feature = "sqlite", not(feature = "postgres")))]
fn cli_migrates_inspects_and_rolls_back_using_a_direct_sqlite_url() {
    let root = temp_dir();
    let directory = root.join("migrations");
    fs::create_dir_all(&directory).unwrap();
    fs::write(
        directory.join("0001_create_probe.up.sql"),
        "CREATE TABLE cli_probe (id INTEGER PRIMARY KEY);",
    )
    .unwrap();
    fs::write(
        directory.join("0001_create_probe.down.sql"),
        "DROP TABLE cli_probe;",
    )
    .unwrap();
    let database_url = format!("sqlite://{}?mode=rwc", root.join("cli.db").display());

    let migrated = Command::new(env!("CARGO_BIN_EXE_afastorm"))
        .args([
            "--database-url",
            &database_url,
            "--dir",
            directory.to_str().unwrap(),
            "migrate",
        ])
        .current_dir(&root)
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(
        migrated.status.success(),
        "{}",
        String::from_utf8_lossy(&migrated.stderr)
    );
    assert!(String::from_utf8_lossy(&migrated.stdout).contains("applied 0001 create probe"));

    let status = Command::new(env!("CARGO_BIN_EXE_afastorm"))
        .args(["--database-url", &database_url, "status"])
        .current_dir(&root)
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(status.status.success());
    assert!(String::from_utf8_lossy(&status.stdout).contains("0001"));

    let rollback = Command::new(env!("CARGO_BIN_EXE_afastorm"))
        .args([
            "--database-url",
            &database_url,
            "--dir",
            directory.to_str().unwrap(),
            "rollback",
            "0001",
        ])
        .current_dir(&root)
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(
        rollback.status.success(),
        "{}",
        String::from_utf8_lossy(&rollback.stderr)
    );
    assert!(String::from_utf8_lossy(&rollback.stdout).contains("rolled back 0001"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(feature = "postgres")]
#[ignore = "requires AFASTORM_TEST_DATABASE_URL pointing to a dedicated PostgreSQL test database"]
fn cli_migrates_inspects_and_rolls_back_using_postgres_url() {
    let database_url = std::env::var("AFASTORM_TEST_DATABASE_URL")
        .expect("AFASTORM_TEST_DATABASE_URL is required");
    let root = temp_dir();
    let directory = root.join("migrations");
    fs::create_dir_all(&directory).unwrap();
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let table = format!("afastorm_cli_pg_{suffix}");
    fs::write(
        directory.join("0001_create_probe.up.sql"),
        format!("CREATE TABLE \"{table}\" (\"id\" BIGINT PRIMARY KEY);"),
    )
    .unwrap();
    fs::write(
        directory.join("0001_create_probe.down.sql"),
        format!("DROP TABLE \"{table}\";"),
    )
    .unwrap();

    let migrated = Command::new(env!("CARGO_BIN_EXE_afastorm"))
        .args([
            "--database-url",
            &database_url,
            "--dir",
            directory.to_str().unwrap(),
            "migrate",
        ])
        .current_dir(&root)
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(
        migrated.status.success(),
        "{}",
        String::from_utf8_lossy(&migrated.stderr)
    );
    assert!(String::from_utf8_lossy(&migrated.stdout).contains("applied 0001"));

    let status = Command::new(env!("CARGO_BIN_EXE_afastorm"))
        .args(["--database-url", &database_url, "status"])
        .current_dir(&root)
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(status.status.success());
    assert!(String::from_utf8_lossy(&status.stdout).contains("0001"));

    let rollback = Command::new(env!("CARGO_BIN_EXE_afastorm"))
        .args([
            "--database-url",
            &database_url,
            "--dir",
            directory.to_str().unwrap(),
            "rollback",
            "0001",
        ])
        .current_dir(&root)
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(
        rollback.status.success(),
        "{}",
        String::from_utf8_lossy(&rollback.stderr)
    );
    assert!(String::from_utf8_lossy(&rollback.stdout).contains("rolled back 0001"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(feature = "mysql")]
#[ignore = "requires AFASTORM_MYSQL_TEST_DATABASE_URL pointing to a dedicated MySQL test database"]
fn cli_migrates_inspects_and_rolls_back_using_mysql_url() {
    let database_url = std::env::var("AFASTORM_MYSQL_TEST_DATABASE_URL")
        .expect("AFASTORM_MYSQL_TEST_DATABASE_URL is required");
    let root = temp_dir();
    let directory = root.join("migrations");
    fs::create_dir_all(&directory).unwrap();
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let table = format!("afastorm_cli_mysql_{suffix}");
    fs::write(
        directory.join("0001_create_probe.up.sql"),
        format!("CREATE TABLE `{table}` (`id` BIGINT PRIMARY KEY);"),
    )
    .unwrap();
    fs::write(
        directory.join("0001_create_probe.down.sql"),
        format!("DROP TABLE `{table}`;"),
    )
    .unwrap();

    let migrated = Command::new(env!("CARGO_BIN_EXE_afastorm"))
        .args([
            "--database-url",
            &database_url,
            "--dir",
            directory.to_str().unwrap(),
            "migrate",
        ])
        .current_dir(&root)
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(
        migrated.status.success(),
        "{}",
        String::from_utf8_lossy(&migrated.stderr)
    );
    assert!(String::from_utf8_lossy(&migrated.stdout).contains("applied 0001"));

    let status = Command::new(env!("CARGO_BIN_EXE_afastorm"))
        .args(["--database-url", &database_url, "status"])
        .current_dir(&root)
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(status.status.success());
    assert!(String::from_utf8_lossy(&status.stdout).contains("0001"));

    let rollback = Command::new(env!("CARGO_BIN_EXE_afastorm"))
        .args([
            "--database-url",
            &database_url,
            "--dir",
            directory.to_str().unwrap(),
            "rollback",
            "0001",
        ])
        .current_dir(&root)
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(
        rollback.status.success(),
        "{}",
        String::from_utf8_lossy(&rollback.stderr)
    );
    assert!(String::from_utf8_lossy(&rollback.stdout).contains("rolled back 0001"));
    fs::remove_dir_all(root).unwrap();
}
