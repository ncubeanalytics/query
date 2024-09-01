use odbc_api::{
    sys::{AttrConnectionPooling, AttrCpMatch},
    Connection, ConnectionOptions, Environment, Error,
};
use once_cell::sync::OnceCell;
use tracing::debug;

static ODBC_ENV: OnceCell<Environment> = OnceCell::new();

/// Initialize a singleton environment using ODBC connection pooling
/// As recommended in
/// https://github.com/pacman82/odbc-api/discussions/392#discussioncomment-6429473
/// https://docs.rs/odbc-api/latest/odbc_api/struct.Connection.html#method.into_cursor
/// https://github.com/AscendingCreations/AxumOdbc/blob/main/src/manager.rs
fn init_odbc_env() -> Result<Environment, Error> {
    // Must be done only once per process before creating an environment
    // https://docs.rs/odbc-api/latest/odbc_api/guide/index.html#connection-pooling

    debug!("Setting up ODBC connection pooling");
    unsafe { Environment::set_connection_pooling(AttrConnectionPooling::DriverAware)? };

    debug!("Setting up the ODBC environment");
    let mut env = Environment::new()?;
    env.set_connection_pooling_matching(AttrCpMatch::Strict)?;
    Ok(env)
}

#[derive(Clone)]
pub struct ODBC {
    /// The ODBC environment we can request connections from.
    env: &'static Environment,

    /// Keep the connection string that we use to get a connection from the ODBC
    /// manager. Since we rely on it for pooling we are going to request a connection
    /// every time we need it. If the manager has one open and available it will
    /// pass it to us, otherwise will open a new one.
    conn_string: String,
}

impl ODBC {
    pub fn new(odbc_connection_string: &str) -> Result<Self, Error> {
        Ok(Self {
            env: ODBC_ENV.get_or_try_init(init_odbc_env)?,
            conn_string: odbc_connection_string.to_owned(),
        })
    }

    pub fn get_conn(&self) -> Result<Connection, Error> {
        self.env
            .connect_with_connection_string(&self.conn_string, ConnectionOptions::default())
    }
}
