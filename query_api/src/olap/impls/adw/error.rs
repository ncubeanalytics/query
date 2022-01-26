use std::fmt;

pub type Result<T> = std::result::Result<T, AzureDWError>;

#[derive(Debug)]
pub enum QueryOrServerError {
    Tiberius(tiberius::error::Error),
    Other(String),
}

impl fmt::Display for QueryOrServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tiberius(e) => write!(f, "{}", e),
            Self::Other(s) => write!(f, "{}", s),
        }
    }
}

#[derive(Debug)]
pub enum AzureDWError {
    Init(bb8_tiberius::Error),
    ConnectionPool(bb8::RunError<bb8_tiberius::Error>),
    QueryOrServer(QueryOrServerError),
}

impl fmt::Display for AzureDWError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Init(e) => write!(f, "Initialization error: {}", e),
            Self::ConnectionPool(e) => write!(f, "Connection pool error: {}", e),
            Self::QueryOrServer(e) => write!(f, "Query or server error: {}", e),
        }
    }
}

impl std::error::Error for AzureDWError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::QueryOrServer(QueryOrServerError::Tiberius(e)) => Some(e),
            Self::QueryOrServer(QueryOrServerError::Other(_)) => None,
            Self::ConnectionPool(e) => Some(e),
            Self::Init(e) => Some(e),
        }
    }
}

impl From<tiberius::error::Error> for AzureDWError {
    fn from(e: tiberius::error::Error) -> AzureDWError {
        Self::QueryOrServer(QueryOrServerError::Tiberius(e))
    }
}

impl From<bb8_tiberius::Error> for AzureDWError {
    fn from(e: bb8_tiberius::Error) -> AzureDWError {
        Self::Init(e)
    }
}

impl From<bb8::RunError<bb8_tiberius::Error>> for AzureDWError {
    fn from(e: bb8::RunError<bb8_tiberius::Error>) -> AzureDWError {
        Self::ConnectionPool(e)
    }
}
