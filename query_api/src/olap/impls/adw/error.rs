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
    Connection(std::io::Error),
    ConnectionPool(deadpool::managed::PoolError<tiberius::error::Error>),
    QueryOrServer(QueryOrServerError),
    ServerUnavailable(tiberius::error::TokenError),
}

impl fmt::Display for AzureDWError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connection(e) => write!(f, "Connection error: {}", e),
            Self::ConnectionPool(e) => write!(f, "Connection pool error: {}", e),
            Self::QueryOrServer(e) => write!(f, "Query or server error: {}", e),
            Self::ServerUnavailable(e) => write!(f, "Server unavailable: {}", e),
        }
    }
}

impl std::error::Error for AzureDWError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Connection(e) => Some(e),
            Self::QueryOrServer(QueryOrServerError::Tiberius(e)) => Some(e),
            Self::QueryOrServer(QueryOrServerError::Other(_)) => None,
            Self::ConnectionPool(e) => Some(e),
            Self::ServerUnavailable(e) => Some(e),
        }
    }
}

impl From<std::io::Error> for AzureDWError {
    fn from(e: std::io::Error) -> AzureDWError {
        Self::Connection(e)
    }
}

mod mssqlerror {
    pub const SESSION_IS_IN_KILL_STATE: u32 = 596;
    pub const CANNOT_CONNECT_TO_PAUSED_DATABASE: u32 = 40892;

    pub const SERVER_UNAVAILABLE_ERRORS: [u32; 2] =
        [SESSION_IS_IN_KILL_STATE, CANNOT_CONNECT_TO_PAUSED_DATABASE];
}

impl From<tiberius::error::Error> for AzureDWError {
    fn from(e: tiberius::error::Error) -> AzureDWError {
        match e {
            // if the error is a Server error we can read its code and specialize the error
            // https://docs.microsoft.com/en-us/sql/relational-databases/errors-events/database-engine-events-and-errors
            tiberius::error::Error::Server(token_error)
                if mssqlerror::SERVER_UNAVAILABLE_ERRORS.contains(&token_error.code()) =>
            {
                Self::ServerUnavailable(token_error)
            }
            _ => Self::QueryOrServer(QueryOrServerError::Tiberius(e)),
        }
    }
}

impl From<deadpool::managed::PoolError<tiberius::error::Error>> for AzureDWError {
    fn from(e: deadpool::managed::PoolError<tiberius::error::Error>) -> AzureDWError {
        match e {
            deadpool::managed::PoolError::Backend(e) => AzureDWError::from(e),
            _ => Self::ConnectionPool(e),
        }
    }
}
