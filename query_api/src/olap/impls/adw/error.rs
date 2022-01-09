use std::fmt;

#[derive(Debug)]
pub enum QueryOrServerError {
    TiberiusError(tiberius::error::Error),
    OtherError(String),
}

impl fmt::Display for QueryOrServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TiberiusError(e) => write!(f, "{}", e),
            Self::OtherError(s) => write!(f, "{}", s),
        }
    }
}

#[derive(Debug)]
pub enum AzureDWError {
    InitError(bb8_tiberius::Error),
    ConnectionPoolError(bb8::RunError<bb8_tiberius::Error>),
    QueryOrServerError(QueryOrServerError),
}

impl fmt::Display for AzureDWError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InitError(e) => write!(f, "Initialization error: {}", e),
            Self::ConnectionPoolError(e) => write!(f, "Connection pool error: {}", e),
            Self::QueryOrServerError(e) => write!(f, "Query or server error: {}", e),
        }
    }
}

impl std::error::Error for AzureDWError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::QueryOrServerError(QueryOrServerError::TiberiusError(e)) => Some(e),
            Self::QueryOrServerError(QueryOrServerError::OtherError(_)) => None,
            Self::ConnectionPoolError(e) => Some(e),
            Self::InitError(e) => Some(e),
        }
    }
}

impl From<tiberius::error::Error> for AzureDWError {
    fn from(e: tiberius::error::Error) -> AzureDWError {
        Self::QueryOrServerError(QueryOrServerError::TiberiusError(e))
    }
}

impl From<bb8_tiberius::Error> for AzureDWError {
    fn from(e: bb8_tiberius::Error) -> AzureDWError {
        Self::InitError(e)
    }
}

impl From<bb8::RunError<bb8_tiberius::Error>> for AzureDWError {
    fn from(e: bb8::RunError<bb8_tiberius::Error>) -> AzureDWError {
        Self::ConnectionPoolError(e)
    }
}
