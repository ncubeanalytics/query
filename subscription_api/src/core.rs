use std::ops::Deref;
use std::sync::Arc;

use lib::schema::SchemaTracker;
use lib::subscription::Subscription;
use lib::validate::error::ValidationError as LibValidationError;

use crate::error::Result;
use crate::validate::validate_query;

/// Temporary placeholder type for storage backend.
pub struct StoragePlaceholder;

pub struct SavedSubscription;

impl StoragePlaceholder {
    fn list(&self, tenant_id: i64) -> Result<Vec<SavedSubscription>> {
        Ok(Vec::new())
    }

    fn add(&self, s: &Subscription) -> Result<SavedSubscription> {
        Ok(SavedSubscription)
    }

    fn delete(&self, tenant_id: i64, s_id: i64) -> Result<SavedSubscription> {
        Ok(SavedSubscription)
    }
}

pub struct Core(Arc<InnerCore>);

pub struct InnerCore {
    schemas: SchemaTracker,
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
    pub fn new(schemas: SchemaTracker, storage: StoragePlaceholder) -> Core {
        InnerCore { schemas, storage }.into()
    }

    pub async fn list(&self, tenant_id: i64) -> Result<Vec<SavedSubscription>> {
        self.storage.list(tenant_id)
    }

    pub async fn add(
        &self,
        subscription: &Subscription,
        schema_id: i64,
        tenant_id: i64,
    ) -> Result<SavedSubscription> {
        let schema = self
            .schemas
            .get(schema_id)
            .await?
            .ok_or_else(|| LibValidationError::schema_not_found(schema_id))?;

        // schema must belong to tenant making the request
        if schema.tenant_id != tenant_id {
            return Err(LibValidationError::schema_not_found(schema_id).into());
        }

        // validate the query
        validate_query(&subscription.query, &schema)?;

        // store the subscription
        self.storage.add(subscription)?;

        Ok(SavedSubscription)
    }

    pub async fn delete(&self, tenant_id: i64, subscription_id: i64) -> Result<SavedSubscription> {
        self.storage.delete(tenant_id, subscription_id)
    }
}
