use async_trait::async_trait;
use deadpool::{managed, Runtime};
use tiberius::{Client, Config};
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};
use tracing::debug;

async fn tcp_connect(addr: String) -> std::io::Result<TcpStream> {
    let tcp = TcpStream::connect(addr).await?;
    tcp.set_nodelay(true)?;
    Ok(tcp)
}

pub async fn client(ado_connection_string: &str) -> tiberius::Result<Client<Compat<TcpStream>>> {
    let config = Config::from_ado_string(ado_connection_string)?;
    let config_1st_attempt = config.clone();
    let tcp = tcp_connect(config_1st_attempt.get_addr()).await?;
    match Client::connect(config_1st_attempt, tcp.compat_write()).await {
        Ok(client) => Ok(client),
        Err(tiberius::error::Error::Routing { host, port }) => {
            let mut config_after_redirect = config.clone();
            config_after_redirect.host(&host);
            config_after_redirect.port(port);
            let tcp = tcp_connect(config_after_redirect.get_addr()).await?;
            Ok(Client::connect(config_after_redirect, tcp.compat_write()).await?)
        }
        Err(e) => Err(e)?,
    }
}

pub struct Manager {
    ado_connection_string: String,
}

impl Manager {
    fn new(ado_connection_string: &str) -> Self {
        Self {
            ado_connection_string: ado_connection_string.to_owned(),
        }
    }
}

#[async_trait]
impl managed::Manager for Manager {
    type Type = Client<Compat<TcpStream>>;
    type Error = tiberius::error::Error;

    async fn create(&self) -> std::result::Result<Self::Type, Self::Error> {
        debug!("Creating a new connection...");
        client(&self.ado_connection_string).await
    }

    async fn recycle(&self, client: &mut Self::Type) -> managed::RecycleResult<Self::Error> {
        // we could run the equivalent of sp_reset_connection here
        // http://web.archive.org/web/20100730003952/http://sqldev.net/articles/sp_reset_connection/default.html
        // but it is not clear what commands make sense to run
        // SQL Alchemy does not run anything either, other than a ROLLBACK if a transaction is open
        // https://docs.sqlalchemy.org/en/14/core/pooling.html#dealing-with-disconnects
        // https://stackoverflow.com/questions/69271738/does-sqlalchemy-reset-the-database-session-between-sqlalchemy-sessions-from-the
        // we don't use transactions at all
        // could revisit this if the SQL commands we send change
        // a sensible thing to do here is to check if the connection is active
        // tiberius does not support checking if the connection is active
        // so the only option left is to fire the simplest query "SELECT 1" and re-use the connection
        // if it responds
        match client.simple_query("SELECT 1").await {
            Ok(_) => {
                debug!("Re-using a connection from the pool");
                Ok(())
            }
            Err(e) => Err(managed::RecycleError::Backend(e)),
        }
    }
}

pub type Pool = managed::Pool<Manager>;

pub fn create_pool(ado_connection_string: &str, config: managed::PoolConfig) -> Pool {
    let mgr = Manager::new(ado_connection_string);
    Pool::builder(mgr)
        .runtime(Runtime::Tokio1)
        .config(config)
        .build()
        .unwrap()
}

pub type PooledClient = managed::Object<Manager>;
