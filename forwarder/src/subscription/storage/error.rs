use std::error::Error;
use std::fmt;

use deadpool_postgres::{config::ConfigError as PoolConfigError, PoolError};
use tokio_postgres::error::Error as PgError;

pub type Result<T> = std::result::Result<T, SubscriptionStorageError>;

#[derive(Debug)]
pub enum SubscriptionStorageError {
    PoolConfig(PoolConfigError),
    Pool(PoolError),
    Postgres(PgError),
}

impl fmt::Display for SubscriptionStorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use SubscriptionStorageError::*;

        match self {
            PoolConfig(e) => write!(f, "Postgres connection pool config error: {}", e),
            Pool(e) => write!(f, "Postgres connection pool error: {}", e),
            Postgres(e) => write!(f, "Postgres error: {}", e),
        }
    }
}

impl Error for SubscriptionStorageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        use SubscriptionStorageError::*;

        match self {
            PoolConfig(e) => Some(e),
            Pool(e) => Some(e),
            Postgres(e) => Some(e),
        }
    }
}

impl From<PoolConfigError> for SubscriptionStorageError {
    fn from(e: PoolConfigError) -> SubscriptionStorageError {
        SubscriptionStorageError::PoolConfig(e)
    }
}

impl From<PoolError> for SubscriptionStorageError {
    fn from(e: PoolError) -> SubscriptionStorageError {
        SubscriptionStorageError::Pool(e)
    }
}

impl From<PgError> for SubscriptionStorageError {
    fn from(e: PgError) -> SubscriptionStorageError {
        SubscriptionStorageError::Postgres(e)
    }
}
