//! Parse a JSON query subscription into structs.

use serde::{Deserialize, Serialize};

use crate::query::Query;

#[derive(Debug, Deserialize)]
pub struct Subscription {
    pub schema_key: String,
    pub query: Query,
    pub delivery: Delivery,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[serde(tag = "type")]
pub enum Delivery {
    #[serde(rename = "powerbi_push_dataset")]
    PowerBIPushDataset {
        workspace_id: String,
        dataset_id: String,
    },
}

impl Delivery {
    /// Return the variant name as &str.
    pub fn type_str(&self) -> &str {
        use Delivery::*;

        match self {
            PowerBIPushDataset { .. } => "powerbi_push_dataset",
        }
    }
}
