use std::error::Error as StdError;
use std::fmt;

use serde::Serialize;

use lib::validate::error::ValidationError as LibValidationError;

pub type ValidationListResult<T> = Result<T, Vec<ValidationError>>;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", tag = "error", content = "details")]
pub enum ValidationError {
    Lib(LibValidationError),
    MetricsPresent,
    DrilldownPresent,
    SourcePresent,
    SortPresent,
    ColumnsPresent,
    LimitPresent,
    TotalsPresent,
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ValidationError::*;

        match self {
            Lib(e) => write!(f, "{}", e),
            MetricsPresent => present_error(f, "Metrics"),
            DrilldownPresent => present_error(f, "Drilldown"),
            SourcePresent => present_error(f, "Source"),
            SortPresent => present_error(f, "Sort"),
            ColumnsPresent => present_error(f, "Columns"),
            LimitPresent => present_error(f, "Limit"),
            TotalsPresent => present_error(f, "Totals"),
        }
    }
}

fn present_error(f: &mut fmt::Formatter<'_>, present_field: &str) -> fmt::Result {
    write!(f, "{} not allowed in subscription queries", present_field)
}

impl StdError for ValidationError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        use ValidationError::*;

        match self {
            Lib(e) => Some(e),
            MetricsPresent | DrilldownPresent | SourcePresent | SortPresent | ColumnsPresent
            | LimitPresent | TotalsPresent => None,
        }
    }
}

impl From<LibValidationError> for ValidationError {
    fn from(e: LibValidationError) -> ValidationError {
        ValidationError::Lib(e)
    }
}
