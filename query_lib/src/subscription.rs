//! Parse a JSON query subscription into structs.

use serde::{Deserialize, Serialize};

use crate::query::Query;

#[derive(Debug, Deserialize, Serialize)]
pub struct Subscription {
    pub query: Query,
    pub delivery: Delivery,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[serde(tag = "type")]
pub enum Delivery {
    PowerBIPushDataset {
        workspace_id: String,
        dataset_id: String,

        // auth
        azure_ad_app_tenant_id: String,
        azure_ad_app_client_id: String,
        azure_ad_app_client_secret: String,
    },
}
