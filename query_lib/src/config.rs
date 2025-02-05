use serde::Deserialize;
use std::collections::HashMap;

#[derive(Clone, Default, Debug, Deserialize)]
#[serde(default)]
pub struct LibrdkafkaConfig {
    #[serde(default)]
    pub config: HashMap<String, String>,
    #[serde(default)]
    pub config_from_file: HashMap<String, String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SchemaTrackerConfig {
    pub topic: String,
    #[serde(default = "default_schema_tracker_disabled")]
    pub disabled: bool,
    pub schema_service_url: String,
    pub librdkafka: LibrdkafkaConfig,
}

const fn default_schema_tracker_disabled() -> bool {
    false
}
