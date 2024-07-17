use std::{char::DecodeUtf16Error, str::Utf8Error};

use odbc_api::Error as ODBCError;
use thiserror::Error;

pub type Result<T> = core::result::Result<T, SparkError>;

#[derive(Error, Debug)]
pub enum SparkError {
    #[error("ODBC error: {0}")]
    ODBC(#[from] ODBCError),
    #[error("Response cursor with no columns")]
    ResNoColumns,
    #[error("Missing response column name")]
    NoColumnName,
    #[error("Could not parse response column name")]
    ResInvalidColumnName(#[from] DecodeUtf16Error),
    #[error("Query execution with no drilldown returned multiple rows")]
    MultipleRowsNoDrilldown,
    #[error("Column value not UTF8")]
    ColValueNotUTF8(#[from] Utf8Error),
    #[error("Unknown column data type")]
    UnknownColumnType,
    #[error("Totals column value cannot be NULL")]
    TotalsColumnNull,
    #[error("Totals column must be BIGINT type")]
    UnexpectedTotalsColumnType,
    #[error("Found multiple totals rows")]
    MultipleTotalRows,
    #[error("Missing totals row")]
    MissingTotals,
}
