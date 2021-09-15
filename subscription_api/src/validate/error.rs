use std::error::Error as StdError;
use std::fmt;

use lib::validate::error::ValidationError as LibValidationError;

pub type ValidationResult<T> = Result<T, ValidationError>;

#[derive(Debug)]
pub enum ValidationError {
    Lib(LibValidationError),
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TODO")
    }
}

impl StdError for ValidationError {}

impl From<LibValidationError> for ValidationError {
    fn from(e: LibValidationError) -> ValidationError {
        ValidationError::Lib(e)
    }
}
