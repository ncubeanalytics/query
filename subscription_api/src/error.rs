use std::error::Error as StdError;
use std::fmt;

use lib::schema::error::Error as SchemaError;
use lib::validate::error::ValidationError as LibValidationError;

use crate::validate::error::ValidationError;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Schema(SchemaError),
    Validation(ValidationError),
    ValidationList(Vec<ValidationError>),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error TODO")
    }
}

impl StdError for Error {}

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
