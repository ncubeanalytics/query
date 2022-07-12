use serde::Deserialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct SchemaTrackerConfig {
    pub topic: String,
    pub disabled: bool,
    pub schema_service_url: String,
    pub librdkafka_config: HashMap<String, String>,
}

impl Default for SchemaTrackerConfig {
    fn default() -> SchemaTrackerConfig {
        SchemaTrackerConfig {
            topic: "schemas".to_string(),
            disabled: false,
            schema_service_url: "http://127.0.0.1:8089".to_owned(),
            librdkafka_config: HashMap::new(),
        }
    }
}
