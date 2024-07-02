use std::ops::Deref;
use std::sync::Arc;

use lib::schema::SchemaTracker;
use lib::subscription::Subscription;
use lib::validate::error::ValidationError as LibValidationError;

use crate::error::Result;
use crate::storage::Storage;
use crate::validate::validate_query;

#[derive(Clone)]
pub struct Core(Arc<InnerCore>);

pub struct InnerCore {
    schemas: Option<Arc<SchemaTracker>>,
    storage: Storage,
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
    pub fn new(storage: Storage, schemas: Option<Arc<SchemaTracker>>) -> Core {
        InnerCore { schemas, storage }.into()
    }

    pub async fn list(
        &self,
        tenant_id: i32,
        schema_key: Option<&str>,
        delivery_type: Option<&str>,
        query: Option<&str>,
    ) -> Result<Vec<u8>> {
        Ok(self
            .storage
            .list(tenant_id, schema_key, delivery_type, query)
            .await?)
    }

    pub async fn add(&self, tenant_id: i32, subscription: &Subscription) -> Result<Vec<u8>> {
        if let Some(ref schemas) = self.schemas {
            let schema = schemas
                .get(&subscription.schema_key)
                .await?
                .ok_or_else(|| LibValidationError::schema_not_found(&subscription.schema_key))?;

            // schema must belong to tenant making the request
            if schema.tenant_id != tenant_id {
                return Err(LibValidationError::schema_not_found(&subscription.schema_key).into());
            }

            // validate the query
            validate_query(&subscription.query, &schema)?;
        }

        // store the subscription
        let buf = self.storage.add(tenant_id, subscription).await?;

        Ok(buf)
    }

    pub async fn remove(&self, tenant_id: i32, subscription_id: i32) -> Result<Vec<u8>> {
        Ok(self.storage.remove(tenant_id, subscription_id).await?)
    }

    // just drop the core instance
    pub fn stop(self) {}
}
