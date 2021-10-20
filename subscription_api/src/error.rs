use std::error::Error as StdError;
use std::fmt;
use std::io::Error as IOError;

use lib::schema::error::Error as SchemaError;
use lib::validate::error::ValidationError as LibValidationError;

use crate::storage::error::StorageError;
use crate::validate::error::ValidationError;

use common::config::ConfigError;
use common::logging::LoggingError;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Config(ConfigError),
    Logging(LoggingError),
    IO(IOError),
    Schema(SchemaError),
    Validation(ValidationError),
    ValidationList(Vec<ValidationError>),
    Storage(StorageError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Error::*;

        match self {
            Config(e) => write!(f, "Config error: {}", e),
            Logging(e) => write!(f, "Logging error: {}", e),
            IO(e) => write!(f, "IO error: {}", e),
            Schema(e) => write!(f, "Schema tracker error: {}", e),
            Validation(e) => write!(f, "Validation error: {}", e),
            ValidationList(e) => {
                write!(f, "Validation errors: ")?;
                for err in e {
                    write!(f, "{}; ", err)?;
                }
                Ok(())
            }
            Storage(e) => write!(f, "Storage error: {}", e),
        }
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        use Error::*;

        match self {
            Config(e) => Some(e),
            Logging(e) => Some(e),
            IO(e) => Some(e),
            Schema(e) => Some(e),
            Validation(e) => Some(e),
            ValidationList(_) => None,
            Storage(e) => Some(e),
        }
    }
}

impl From<ConfigError> for Error {
    fn from(e: ConfigError) -> Error {
        Error::Config(e)
    }
}

impl From<LoggingError> for Error {
    fn from(e: LoggingError) -> Error {
        Error::Logging(e)
    }
}

impl From<IOError> for Error {
    fn from(e: IOError) -> Error {
        Error::IO(e)
    }
}

impl From<SchemaError> for Error {
    fn from(e: SchemaError) -> Error {
        Error::Schema(e)
    }
}

impl From<ValidationError> for Error {
    fn from(e: ValidationError) -> Error {
        Error::Validation(e)
    }
}

impl From<LibValidationError> for Error {
    fn from(e: LibValidationError) -> Error {
        Error::Validation(e.into())
    }
}

impl From<Vec<ValidationError>> for Error {
    fn from(e: Vec<ValidationError>) -> Error {
        Error::ValidationList(e)
    }
}

impl From<StorageError> for Error {
    fn from(e: StorageError) -> Error {
        Error::Storage(e)
    }
}
