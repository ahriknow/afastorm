use crate::{Error, Result};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OrmDriver {
    Sqlite,
    Postgres,
    Custom,
}

impl std::str::FromStr for OrmDriver {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "sqlite" => Ok(Self::Sqlite),
            "postgres" | "postgresql" | "pg" => Ok(Self::Postgres),
            _ => Err(Error::Config(format!(
                "unsupported ORM driver `{value}`; expected `sqlite` or `postgres`"
            ))),
        }
    }
}
