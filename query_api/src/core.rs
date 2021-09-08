//! Core brings together all components (OLAP, Schemas, validation,
//! business logic, etc...) and exposes a way to run a given query.

use std::ops::Deref;
use std::sync::Arc;

use json::JsonValue;
use tracing::error;

use lib::parse::query::Query;
use lib::schema::SchemaTracker;
use lib::validate::{error::ValidationError, validate_extend};

use crate::error::Result;
use crate::olap::impls::ch::Clickhouse;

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
        InnerCore { schemas, ch }.into()
    }

    pub async fn run_query(
        &self,
        query: Query,
        tenant_id: i64,
        schema_id: i64,
    ) -> Result<JsonValue> {
        // get the schema
        let schema = self
            .schemas
            .get(schema_id)
            .await?
            .ok_or_else(|| ValidationError::schema_not_found(schema_id))?;

        // check that schema belongs to requesting tenant
        if schema.tenant_id != tenant_id {
            return Err(ValidationError::schema_not_found(schema_id).into());
        }

        // validate the query
        let extended = validate_extend(query, &schema)?;

        // run the query
        self.ch.run(&extended).await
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
