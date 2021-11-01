use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Deserializer};

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct KafkaConfig {
    pub librdkafka_config: HashMap<String, String>,
    /// Timeout to use for Kafka broker interactions, in ms. 0 => never timeout
    #[serde(deserialize_with = "deserialize_duration")]
    pub fetch_timeout_millis: Duration,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct SchemasKafkaConfig {
    pub topic: String,
    pub disabled: bool,
}

impl Default for KafkaConfig {
    fn default() -> KafkaConfig {
        KafkaConfig {
            librdkafka_config: HashMap::new(),
            fetch_timeout_millis: Duration::from_secs(10),
        }
    }
}

impl Default for SchemasKafkaConfig {
    fn default() -> SchemasKafkaConfig {
        SchemasKafkaConfig {
            topic: "schemas".to_string(),
            disabled: false,
        }
    }
}

fn deserialize_duration<'de, D>(deserializer: D) -> Result<Duration, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Duration::from_millis(u64::deserialize(deserializer)?))
}
