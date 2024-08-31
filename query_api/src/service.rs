use std::collections::HashMap;
use std::sync::Arc;

use tracing::error;

use lib::schema::{start_schema_tracker, SchemaTrackerHandle};

use crate::config::{Config, SchemaTable};
use crate::core::Core;
use crate::error::Result;
use crate::http::Server;

pub struct Service {
    http_server: Server,
    schema_tracker_handle: Arc<SchemaTrackerHandle>,
}

impl Service {
    pub async fn start<Olap>(config: Config, olap: Olap) -> Result<Service>
    where
        Olap: crate::olap::Olap + Send + Sync + 'static,
    {
        // start schema tracker
        let schema_tracker_handle = Arc::new(start_schema_tracker(&config.schema_tracker).await?);

        let schema_table: HashMap<String, String> = config
            .schema_table
            .iter()
            .map(|SchemaTable { schema_key, table }| (schema_key.clone(), table.clone()))
            .collect();

        let core = Core::new(schema_tracker_handle.clone(), olap, schema_table);

        // start http api server
        let http_server = Server::start(&config, core).await?;

        Ok(Service {
            http_server,
            schema_tracker_handle,
        })
    }

    /// Make sure that core is no longer used anywhere before calling this
    /// method.
    pub async fn stop(self) {
        self.http_server.stop().await;

        if let Ok(schema_tracker_handle) = Arc::try_unwrap(self.schema_tracker_handle) {
            if let Err(err) = schema_tracker_handle.stop().await {
                error!("Error stopping schema tracker: {}", err);
            }
        } else {
            error!("Schema tracker has more than one reference alive");
        }
    }
}
