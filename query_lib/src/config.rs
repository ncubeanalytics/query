use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Deserializer};

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct KafkaConfig {
    pub librdkafka_config: HashMap<String, String>,
    /// Timeout to use for Kafka broker interactions, in ms. 0 => never timeout
    #[serde(deserialize_with = "deserialize_duration")]
    pub fetch_timeout_millis: Option<Duration>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct SchemaTrackerConfig {
    pub topic: String,
    pub disabled: bool,
    pub schema_service_url: Option<String>,
    pub kafka: KafkaConfig,
}

impl Default for KafkaConfig {
    fn default() -> KafkaConfig {
        KafkaConfig {
            librdkafka_config: HashMap::new(),
            fetch_timeout_millis: None,
        }
    }
}

impl Default for SchemaTrackerConfig {
    fn default() -> SchemaTrackerConfig {
        SchemaTrackerConfig {
            topic: "schemas".to_string(),
            disabled: false,
            schema_service_url: None,
            kafka: Default::default(),
        }
    }
}

fn deserialize_duration<'de, D>(deserializer: D) -> Result<Option<Duration>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = u64::deserialize(deserializer)?;
    if val == 0 {
        Ok(None)
    } else {
        Ok(Some(Duration::from_millis(val)))
    }
}
