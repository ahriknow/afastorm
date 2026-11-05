use afastorm::{Orm, OrmDriver};
#[cfg(feature = "sqlite")]
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn parses_driver_aliases_and_rejects_unknown_names() {
    assert_eq!("sqlite".parse::<OrmDriver>().unwrap(), OrmDriver::Sqlite);
    assert_eq!(
        "postgres".parse::<OrmDriver>().unwrap(),
        OrmDriver::Postgres
    );
    assert_eq!(
        "postgresql".parse::<OrmDriver>().unwrap(),
        OrmDriver::Postgres
    );
    assert_eq!("pg".parse::<OrmDriver>().unwrap(), OrmDriver::Postgres);
    assert!("mysql".parse::<OrmDriver>().is_err());
}

#[tokio::test]
async fn connect_requires_a_supported_connection_url_scheme() {
    let error = match Orm::connect("mysql://localhost/database").await {
        Err(error) => error,
        Ok(_) => panic!("unsupported URL scheme unexpectedly connected"),
    };
    assert!(error.to_string().contains("database URL must start"));
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn admin_settings_are_provided_as_connection_builders() {
    let orm = Orm::connect("sqlite::memory:")
        .await
        .expect("connect in-memory SQLite")
        .with_admin_token("secret")
        .with_admin_url("/backoffice");

    assert_eq!(orm.admin_token(), Some("secret"));
    assert_eq!(orm.admin_url(), Some("/backoffice"));
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn sqlite_accepts_a_file_connection_url() {
    let path = std::env::temp_dir().join(format!(
        "afastorm-url-{}-{}.db",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let orm = Orm::connect(url).await.expect("connect using SQLite URL");
    assert_eq!(orm.driver(), OrmDriver::Sqlite);
    drop(orm);
    assert!(path.exists());
    std::fs::remove_file(path).unwrap();
}
