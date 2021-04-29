//! Core brings together all components (OLAP, Schemas, validation,
//! business logic, etc...) and exposes a way to run a given query.

use std::ops::Deref;
use std::sync::Arc;

use json::JsonValue;
use tracing::error;

use crate::error::{Result, ValidationError};
use crate::olap::impls::ch::Clickhouse;
use crate::parse::Query;
use crate::schema::SchemaTracker;

/// Thread safe, cheap clone.
#[derive(Debug, Clone)]
pub struct Core(Arc<InnerCore>);

#[derive(Debug)]
pub struct InnerCore {
    schemas: SchemaTracker,
    ch: Clickhouse,
}

impl Deref for Core {
    type Target = InnerCore;

    fn deref(&self) -> &InnerCore {
        &self.0
    }
}

impl From<InnerCore> for Core {
    fn from(i: InnerCore) -> Core {
        Core(Arc::new(i))
    }
}

impl Core {
    pub fn new(schemas: SchemaTracker, ch: Clickhouse) -> Core {
        InnerCore { ch, schemas }.into()
    }

    pub async fn run_query(&self, query: Query, schema_id: i64) -> Result<JsonValue> {
        // get the schema
        let schema = self
            .schemas
            .get(schema_id)
            .await?
            .ok_or_else(|| ValidationError::schema_not_found(schema_id))?;

        // TODO: validate the query

        // run the query
        let result_rows = self.ch.run(&query, &schema).await?;

        Ok(json::object! {
            "data": result_rows
        })
    }

    /// Make sure that core is no longer used anywhere before calling this
    /// method.
    pub async fn stop(self) {
        if let Ok(core) = Arc::try_unwrap(self.0) {
            if let Err(err) = core.schemas.stop().await {
                error!(%err, "Error closing schema tracker");
            }
        } else {
            // TODO: Handle situation where core has more than one live
            // reference (force close)
            error!("Core has more than one reference alive");
        }
    }
}
