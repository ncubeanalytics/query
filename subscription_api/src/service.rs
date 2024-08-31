use std::sync::Arc;

use tracing::{error, info};

use lib::schema::{start_schema_tracker, SchemaTrackerHandle};

use crate::config::Config;
use crate::core::Core;
use crate::error::Result;
use crate::http::Server;
use crate::storage::Storage;

pub struct Service {
    http_server: Server,
    schema_tracker_handle: Option<Arc<SchemaTrackerHandle>>,
}

impl Service {
    pub async fn start(config: &Config) -> Result<Service> {
        let schema_tracker_handle = if config.schema_tracker.disabled {
            info!("Schema tracker is disabled");
            None
        } else {
            Some(Arc::new(
                start_schema_tracker(&config.schema_tracker).await?,
            ))
        };

        let storage =
            Storage::new(&config.postgres, config.service.run_db_migrations_on_start).await?;
        let core = Core::new(storage, schema_tracker_handle.clone());
        let http_server = Server::start(&config, core).await?;

        Ok(Service {
            http_server,
            schema_tracker_handle,
        })
    }

    pub async fn stop(self) {
        self.http_server.stop().await;

        if let Some(schema_tracker_handle) = self.schema_tracker_handle {
            if let Ok(schema_tracker_handle) = Arc::try_unwrap(schema_tracker_handle) {
                if let Err(err) = schema_tracker_handle.stop().await {
                    error!("Error stopping schema tracker: {}", err);
                }
            } else {
                error!("Schema tracker has more than one reference alive");
            }
        }
    }
}
