use std::collections::HashMap;
use std::sync::Arc;

use tracing::error;

use lib::schema::start_schema_tracker;

use crate::config::{Config, SchemaTable};
use crate::core::Core;
use crate::error::Result;
use crate::http::Server;
use crate::olap::Olap;

pub struct Service<O> {
    core: Arc<Core<O>>,
    http_server: Server,
}

impl<O> Service<O>
where
    O: Olap + Send + Sync + 'static,
{
    pub async fn start(config: Config, olap: O) -> Result<Service<O>> {
        // start schema tracker
        let schema_tracker_handle = start_schema_tracker(&config.schema_tracker).await?;

        let schema_table: HashMap<String, String> = config
            .schema_table
            .iter()
            .map(|SchemaTable { schema_key, table }| (schema_key.clone(), table.clone()))
            .collect();

        let core = Arc::new(Core::new(schema_tracker_handle, olap, schema_table));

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
