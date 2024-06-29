use odbc_api::Error as ODBCError;
use thiserror::Error;

pub type Result<T> = core::result::Result<T, SparkError>;

#[derive(Error, Debug)]
pub enum SparkError {
    #[error("ODBC error: {0}")]
    ODBC(#[from] ODBCError),
}
