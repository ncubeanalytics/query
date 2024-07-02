use std::time::Duration;

use async_trait::async_trait;
use json::JsonValue;
use lib::validate::ExtendedQueries;

use crate::config::SparkConfig;
use crate::olap::Olap;

use odbc_api::{
    buffers::TextRowSet,
    sys::{AttrConnectionPooling, AttrCpMatch},
    Connection, ConnectionOptions, Cursor, Environment, ParameterCollectionRef, ResultSetMetadata,
};

mod error;
mod sql;

pub use error::{Result, SparkError};

#[async_trait]
impl Olap for Spark {
    async fn run(
        &self,
        extended_queries: &ExtendedQueries,
        table: &str,
    ) -> crate::error::Result<JsonValue> {
        unimplemented!()
    }
}

pub struct Spark {
    odbc: ODBC,
}

impl Spark {
    pub fn new(config: SparkConfig) -> Result<Self> {
        Ok(Self {
            odbc: ODBC::new(config)?,
        })
    }
}

struct ODBC {
    /// The ODBC environment that handles connection pooling and we can request
    /// connections from.
    env: Environment,

    /// Keep the connection string that we use to get a connection from the ODBC
    /// manager. Since we rely on it for pooling we are going to request a connection
    /// every time we need it. If the manager has one open and available it will
    /// pass it to us, otherwise will open a new one.
    conn_string: String,
}

impl ODBC {
    fn new(config: SparkConfig) -> Result<Self> {
        Self::activate_connection_pooling()?;

        let mut env = Environment::new()?;
        env.set_connection_pooling_matching(AttrCpMatch::Strict)?;

        Ok(Self {
            env,
            conn_string: config.odbc_connection_string,
        })
    }

    /// This must be done only once per process, before creating any new Environments.
    /// More details:
    /// https://docs.rs/odbc-api/latest/odbc_api/guide/index.html#connection-pooling
    fn activate_connection_pooling() -> Result<()> {
        unsafe {
            Environment::set_connection_pooling(AttrConnectionPooling::DriverAware)
                .map_err(Into::into)
        }
    }

    fn get_conn(&self) -> Result<Connection> {
        self.env
            .connect_with_connection_string(&self.conn_string, ConnectionOptions::default())
            .map_err(Into::into)
    }
}
