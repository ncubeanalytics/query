use std::sync::Arc;

use crate::config::Config;
use crate::core::Core;
use crate::error::Result;
use crate::http::Server;
use crate::olap::impls::ch::Clickhouse;
use crate::schema::SchemaTracker;

pub struct Service {
    core: Core,
    http_server: Server,
}

impl Service {
    pub async fn start(config: Config) -> Result<Service> {
        let config = Arc::new(config);

        // start schema tracker
        let schemas = SchemaTracker::start(config.kafka.clone(), config.schemas.clone()).await?;

        // create clickhouse client
        let ch = Clickhouse::new(config.clone())?;

        let core = Core::new(schemas, ch);

        // start http api server
        let http_server = Server::start(config, core.clone()).await;

        Ok(Service { core, http_server })
    }

    pub async fn stop(self) {
        self.http_server.stop().await;
        self.core.stop().await;
    }
}
