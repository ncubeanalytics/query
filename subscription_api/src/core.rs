use std::ops::Deref;
use std::sync::Arc;

use lib::schema::SchemaTracker;
use lib::subscription::Subscription;
use lib::validate::error::ValidationError as LibValidationError;

use crate::error::Result;
use crate::validate::validate_query;

/// Temporary placeholder type for storage backend.
#[derive(Debug)]
pub struct StoragePlaceholder;

impl StoragePlaceholder {
    fn list(&self, tenant_id: i64) -> Result<Vec<u8>> {
        Ok(Vec::new())
    }

    fn add(&self, tenant_id: i64, s: &Subscription) -> Result<Vec<u8>> {
        Ok(Vec::new())
    }

    fn remove(&self, tenant_id: i64, s_id: u64) -> Result<Vec<u8>> {
        Ok(Vec::new())
    }
}

#[derive(Debug, Clone)]
pub struct Core(Arc<InnerCore>);

#[derive(Debug)]
pub struct InnerCore {
    schemas: Arc<SchemaTracker>,
    storage: StoragePlaceholder,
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
    pub fn new(schemas: Arc<SchemaTracker>, storage: StoragePlaceholder) -> Core {
        InnerCore { schemas, storage }.into()
    }

    pub async fn list(&self, tenant_id: i32) -> Result<Vec<u8>> {
        self.storage.list(tenant_id)
    }

    pub async fn add(&self, tenant_id: i32, subscription: &Subscription) -> Result<Vec<u8>> {
        let schema = self
            .schemas
            .get(subscription.schema_id)
            .await?
            .ok_or_else(|| LibValidationError::schema_not_found(subscription.schema_id))?;

        // schema must belong to tenant making the request
        if schema.tenant_id != tenant_id {
            return Err(LibValidationError::schema_not_found(subscription.schema_id).into());
        }

        // validate the query
        validate_query(&subscription.query, &schema)?;

        // store the subscription
        let buf = self.storage.add(tenant_id, subscription)?;

        Ok(buf)
    }

    pub async fn remove(&self, tenant_id: i32, subscription_id: i32) -> Result<Vec<u8>> {
        self.storage.remove(tenant_id, subscription_id)
    }

    // just drop the core instance
    pub fn stop(self) {}
}
