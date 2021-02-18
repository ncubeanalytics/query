use serde::Deserialize;

use common::{config::CommonConfig, logging::LoggingConfig};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    pub logging: LoggingConfig,
    pub kafka: KafkaConfig,
}

impl CommonConfig for Config {
    const ENV_CONFIG: &'static str = "NCUBE_QUERY_API_CONFIG";
}

#[derive(Debug, Deserialize)]
pub struct KafkaConfig {
    pub servers: String,
    pub schemas_group_id: String,
    pub schema_topic: String,
}

impl Default for KafkaConfig {
    fn default() -> KafkaConfig {
        KafkaConfig {
            servers: "127.0.0.1".to_string(),
            schemas_group_id: "query_api".to_string(),
            schema_topic: "schemas".to_string(),
        }
    }
}
