use tracing::{debug, info};

use common::config::CommonConfig;

use subscription_api::{Config, Result, Service};

#[cfg(unix)]
use unix::*;

fn main() -> Result<()> {
    let config = Config::load()?;
    debug!("Config: {:?}", config);

    let _guard = common::logging::Logging::pre_runtime_init(
        &config.logging,
        subscription_api::PKG_NAME,
        subscription_api::PKG_VERSION,
    )?;

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(run(config))
}

async fn run(config: Config) -> Result<()> {
    let _logging = common::logging::Logging::init(
        config.logging.clone(),
        subscription_api::PKG_NAME,
        subscription_api::PKG_VERSION,
        common::logging::TokioRuntime::MultiThread,
    )?;

    let service = Service::start(&config).await?;
    info!("Service started");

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
