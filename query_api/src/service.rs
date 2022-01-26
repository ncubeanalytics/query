use std::collections::HashMap;
use std::sync::Arc;

use tracing::error;

use lib::schema::SchemaTracker;

use crate::config::{Config, OlapEngine, SchemaTable};
use crate::core::Core;
use crate::error::Result;
use crate::http::Server;
use crate::olap::impls::adw::AzureDW;
use crate::olap::impls::ch::Clickhouse;

pub struct Service {
    core: Arc<Core<AzureDW>>,
    http_server: Server,
}

impl Service {
    pub async fn start(config: Config) -> Result<Service> {
        // start schema tracker
        let schemas = SchemaTracker::start(&config.schema_tracker).await?;

        // create clickhouse client
        let azdw;
        match &config.olap_engine {
            OlapEngine::AzureDW(azure_dw_config) => {
                azdw = AzureDW::new(
                    &azure_dw_config.ado_connection_string,
                    azure_dw_config.connection_pool_size,
                )?;
            }
            OlapEngine::ClickHouse(clickhouse_config) => {
                Clickhouse::new(clickhouse_config)?;
                panic!("clickhouse!")
            }
        };

        let schema_table: HashMap<i32, String> = config
            .schema_table
            .iter()
            .map(|SchemaTable { schema_id, table }| (*schema_id, table.clone()))
            .collect();

        let core = Arc::new(Core::new(schemas, azdw, schema_table));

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
