use std::error::Error;
use std::fmt;

use serde::Serialize;

use deadpool_postgres::{ConfigError as PoolConfigError, CreatePoolError, PoolError};
use tokio_postgres::error::Error as PgError;

pub type Result<T> = std::result::Result<T, StorageError>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case", tag = "error", content = "details")]
pub enum StorageError {
    #[serde(skip_serializing)]
    PoolConfig(PoolConfigError),
    #[serde(skip_serializing)]
    Pool(PoolError),
    #[serde(skip_serializing)]
    PoolCreate(CreatePoolError),
    #[serde(skip_serializing)]
    Postgres(PgError),
    // the only user facing error:
    SubscriptionNotFound {
        id: i32,
    },
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use StorageError::*;

        match self {
            PoolConfig(e) => write!(f, "Postgres connection pool config error: {}", e),
            Pool(e) => write!(f, "Postgres connection pool error: {}", e),
            PoolCreate(e) => write!(f, "Postgres connection pool creation: {}", e),
            Postgres(e) => write!(f, "Postgres error: {}", e),
            SubscriptionNotFound { id } => {
                write!(f, "Subscription with id {} not found", id)
            }
        }
    }
}

impl StorageError {
    pub fn subscription_not_found(id: i32) -> StorageError {
        StorageError::SubscriptionNotFound { id }
    }
}

impl Error for StorageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        use StorageError::*;

        match self {
            PoolConfig(e) => Some(e),
            Pool(e) => Some(e),
            PoolCreate(e) => Some(e),
            Postgres(e) => Some(e),
            SubscriptionNotFound { .. } => None,
        }
    }
}

impl From<PoolConfigError> for StorageError {
    fn from(e: PoolConfigError) -> StorageError {
        StorageError::PoolConfig(e)
    }
}

impl From<PoolError> for StorageError {
    fn from(e: PoolError) -> StorageError {
        StorageError::Pool(e)
    }
}

impl From<CreatePoolError> for StorageError {
    fn from(e: CreatePoolError) -> StorageError {
        StorageError::PoolCreate(e)
    }
}

impl From<PgError> for StorageError {
    fn from(e: PgError) -> StorageError {
        StorageError::Postgres(e)
    }
}
