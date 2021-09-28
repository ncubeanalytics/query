use std::sync::Arc;

use tracing::error;

use lib::schema::SchemaTracker;

use crate::config::Config;
use crate::core::{Core, StoragePlaceholder};
use crate::error::Result;
use crate::http::Server;

pub struct Service {
    core: Core,
    http_server: Server,
    schemas: Arc<SchemaTracker>,
}

impl Service {
    pub async fn start(config: Config) -> Result<Service> {
        let config = Arc::new(config);

        // start schema tracker
        let schemas =
            Arc::new(SchemaTracker::start(config.kafka.clone(), config.schemas.clone()).await?);

        // init storage
        let storage = StoragePlaceholder;

        let core = Core::new(schemas.clone(), storage);

        // start http api server
        let http_server = Server::start(config, core.clone()).await;

        Ok(Service {
            core,
            http_server,
            schemas,
        })
    }

    pub async fn stop(self) {
        self.http_server.stop().await;
        self.core.stop();

        if let Ok(schemas) = Arc::try_unwrap(self.schemas) {
            if let Err(err) = schemas.stop().await {
                error!("Error stopping schema tracker: {}", err);
            }
        } else {
            error!("Schema tracker has more than one reference alive");
        }
    }
}
