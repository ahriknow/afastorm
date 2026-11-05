use std::fmt;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug)]
pub enum Error {
    Config(String),
    Connect { driver: String, source: sqlx::Error },
    Sqlx(sqlx::Error),
    InvalidIdentifier(String),
    MissingPrimaryKey,
    OptimisticLock,
    ModelNotRegistered(&'static str),
    UnsupportedFieldType(&'static str),
    Query(String),
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(message) => write!(formatter, "configuration error: {message}"),
            Self::Connect { driver, .. } => {
                write!(formatter, "database connection failed for {driver}")
            }
            Self::Sqlx(error) => write!(formatter, "SQLx error: {error}"),
            Self::InvalidIdentifier(identifier) => {
                write!(formatter, "invalid SQL identifier: {identifier}")
            }
            Self::MissingPrimaryKey => formatter.write_str("model has no primary key"),
            Self::OptimisticLock => formatter.write_str("optimistic lock conflict"),
            Self::ModelNotRegistered(model) => {
                write!(formatter, "model `{model}` is not registered")
            }
            Self::UnsupportedFieldType(field_type) => {
                write!(formatter, "unsupported model field type: {field_type}")
            }
            Self::Query(message) => write!(formatter, "invalid query: {message}"),
            Self::Io(error) => write!(formatter, "I/O error: {error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Connect { source, .. } => Some(source),
            Self::Sqlx(source) => Some(source),
            Self::Io(source) => Some(source),
            _ => None,
        }
    }
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Self::Sqlx(error)
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}
