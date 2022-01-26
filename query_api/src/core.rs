//! Core brings together all components (OLAP, Schemas, validation,
//! business logic, etc...) and exposes a way to run a given query.

use json::JsonValue;
use std::collections::HashMap;
use tracing::error;

use lib::query::Query;
use lib::schema::SchemaTracker;
use lib::validate::{error::ValidationError, validate_extend};

use crate::error::Result;
use crate::olap::Olap;

#[derive(Debug)]
pub struct Core<O> {
    schemas: SchemaTracker,
    olap: O,
    schema_table: HashMap<i32, String>,
}

impl<O> Core<O>
where
    O: Olap,
{
    pub fn new(schemas: SchemaTracker, olap: O, schema_table: HashMap<i32, String>) -> Core<O> {
        Core {
            schemas,
            olap,
            schema_table,
        }
    }

    pub async fn run_query(
        &self,
        query: Query,
        tenant_id: i32,
        schema_id: i32,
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

        let table = self
            .schema_table
            .get(&schema_id)
            .ok_or_else(|| ValidationError::schema_not_configured(schema_id))?;

        // validate the query
        let extended = validate_extend(query, &schema)?;

        // run the query
        self.olap.run(&extended, table).await
    }

    pub async fn stop(self) {
        if let Err(err) = self.schemas.stop().await {
            error!(%err, "Error closing schema tracker");
        }
    }
}
