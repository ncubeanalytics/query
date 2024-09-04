use std::time::Duration;
use tracing::{debug, info};

use common::config::CommonConfig;

use query_api::{
    config::OlapEngineConfig,
    olap::{
        impls::{adw::AzureDW, ch::Clickhouse, spark::Spark},
        Olap,
    },
    Config, Result, Service,
};

#[cfg(unix)]
use unix::*;

fn main() -> Result<()> {
    let config = Config::load()?;
    debug!("Config: {:?}", config);

    let _guard = common::logging::Logging::pre_runtime_init(
        &config.logging,
        query_api::PKG_NAME,
        query_api::PKG_VERSION,
    )?;

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        // using blocking threads to launch Spark ODBC queries, keep them around for a while
        .thread_keep_alive(Duration::from_millis(300000 /* 5 min */))
        .build()
        .unwrap()
        .block_on(run(config))
}

async fn run(config: Config) -> Result<()> {
    let _logging = common::logging::Logging::init(
        config.logging.clone(),
        query_api::PKG_NAME,
        query_api::PKG_VERSION,
        common::logging::TokioRuntime::MultiThread,
    )?;

    match config.olap_engine.clone() {
        OlapEngineConfig::AzureDW(adw_config) => {
            info!("Starting service with Azure DW OLAP engine.");
            let ado_connection_string =
                std::fs::read_to_string(&adw_config.ado_connection_string_path)?;
            let adw = AzureDW::new(&ado_connection_string, adw_config.connection_pool_size)?;
            run_service(config, adw).await
        }

        OlapEngineConfig::ClickHouse(ch_config) => {
            info!("Starting service with Clickhouse OLAP engine.");
            let ch = Clickhouse::new(&ch_config)?;
            run_service(config, ch).await
        }

        OlapEngineConfig::Spark(spark_config) => {
            info!("Starting service with Spark OLAP engine.");
            let odbc_connection_string =
                std::fs::read_to_string(&spark_config.odbc_connection_string_path)?;
            let spark = Spark::new(&odbc_connection_string)?;
            run_service(config, spark).await
        }
    }
}

async fn run_service<O>(config: Config, olap: O) -> Result<()>
where
    O: Olap + Send + Sync + 'static,
{
    let service = Service::start(config, olap).await?;

    close_signal().await?;
    debug!("Received close signal");

    info!("Shutting down service");
    service.stop().await;

    Ok(())
}

#[cfg(windows)]
async fn close_signal() -> Result<()> {
    signal::ctrl_c().await?
}

#[cfg(unix)]
mod unix {
    use super::*;
    use futures::{
        pin_mut,
        stream::{select_all, Stream, StreamExt},
    };
    use tokio::signal::unix::{self, Signal, SignalKind};

    pub async fn close_signal() -> Result<()> {
        let sigint = signal_to_stream(unix::signal(SignalKind::interrupt())?);
        let sigterm = signal_to_stream(unix::signal(SignalKind::terminate())?);
        let sigquit = signal_to_stream(unix::signal(SignalKind::quit())?);

        pin_mut!(sigint);
        pin_mut!(sigterm);
        pin_mut!(sigquit);

        select_all(vec![sigint, sigterm, sigquit]).next().await;

        Ok(())
    }

    fn signal_to_stream(mut sig: Signal) -> impl Stream<Item = Option<()>> {
        async_stream::stream! {
                        yield sig.recv().await

        }
    }
}
