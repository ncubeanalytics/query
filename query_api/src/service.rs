use std::sync::Arc;

use lib::schema::SchemaTracker;

use crate::config::Config;
use crate::core::Core;
use crate::error::Result;
use crate::http::Server;
use crate::olap::impls::ch::Clickhouse;

pub struct Service {
    core: Core,
    http_server: Server,
}

impl Service {
    pub async fn start(config: Config) -> Result<Service> {
        let config = Arc::new(config);

        // start schema tracker
        let schemas = SchemaTracker::start(&config.kafka, &config.schemas.topic).await?;

        // create clickhouse client
        let ch = Clickhouse::new(&config)?;

        let core = Core::new(schemas, ch);

        // start http api server
        let http_server = Server::start(&config, core.clone()).await;

        Ok(Service { core, http_server })
    }

    pub async fn stop(self) {
        self.http_server.stop().await;
        self.core.stop().await;
    }
}
