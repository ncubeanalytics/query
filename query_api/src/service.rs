use std::sync::Arc;

use tracing::error;

use lib::schema::SchemaTracker;

use crate::config::Config;
use crate::core::Core;
use crate::error::Result;
use crate::http::Server;
use crate::olap::impls::ch::Clickhouse;

pub struct Service {
    core: Arc<Core<Clickhouse>>,
    http_server: Server,
}

impl Service {
    pub async fn start(config: Config) -> Result<Service> {
        let config = Arc::new(config);

        // start schema tracker
        let schemas = SchemaTracker::start(&config.kafka, &config.schemas).await?;

        // create clickhouse client
        let ch = Clickhouse::new(&config)?;

        let core = Arc::new(Core::new(schemas, ch));

        // start http api server
        let http_server = Server::start(&config, core.clone()).await;

        Ok(Service { core, http_server })
    }

    /// Make sure that core is no longer used anywhere before calling this
    /// method.
    pub async fn stop(self) {
        self.http_server.stop().await;

        if let Ok(core) = Arc::try_unwrap(self.core) {
            core.stop().await
        } else {
            // TODO: Handle situation where core has more than one live
            // reference (force close)
            error!("Core has more than one reference alive");
        }
    }
}
