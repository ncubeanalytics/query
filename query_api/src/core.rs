//! Core brings together all components (OLAP, Schemas, validation,
//! business logic, etc...) and exposes a way to run a given query.

use json::JsonValue;
use std::collections::HashMap;
use std::sync::Arc;

use lib::query::Query;
use lib::schema::SchemaTrackerHandle;
use lib::validate::{error::ValidationError, validate_extend};

use crate::error::Result;

#[derive(Debug)]
pub struct Core<Olap> {
    schema_tracker_handle: Arc<SchemaTrackerHandle>,
    olap: Olap,
    schema_table: HashMap<String, String>,
}

impl<Olap> Core<Olap>
where
    Olap: crate::olap::Olap,
{
    pub fn new(
        schema_tracker_handle: Arc<SchemaTrackerHandle>,
        olap: Olap,
        schema_table: HashMap<String, String>,
    ) -> Core<Olap> {
        Core {
            schema_tracker_handle,
            olap,
            schema_table,
        }
    }

    pub async fn run_query(
        &self,
        query: Query,
        tenant_id: i32,
        schema_key: &str,
    ) -> Result<JsonValue> {
        // get the schema
        let schema = self
            .schema_tracker_handle
            .get(schema_key)
            .await?
            .ok_or_else(|| ValidationError::schema_not_found(schema_key))?;

        // check that schema belongs to requesting tenant
        if schema.tenant_id != tenant_id {
            return Err(ValidationError::schema_not_found(schema_key).into());
        }

        let table = self
            .schema_table
            .get(schema_key)
            .ok_or_else(|| ValidationError::schema_not_configured(schema_key))?;

        // validate the query
        let extended = validate_extend(query, &schema)?;

        // run the query
        self.olap.run(&extended, table).await
    }
}
