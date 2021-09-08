use std::time::Duration;

use rdkafka::util::Timeout;
use serde::{Deserialize, Deserializer};

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct KafkaConfig {
    pub servers: String,
    /// Timeout to use for Kafka broker interactions, in ms. 0 => never timeout
    #[serde(deserialize_with = "deserialize_kafka_timeout")]
    pub timeout: Timeout,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct SchemasKafkaConfig {
    pub group_id: String,
    pub topic: String,
}

impl Default for KafkaConfig {
    fn default() -> KafkaConfig {
        KafkaConfig {
            servers: "127.0.0.1:19092".to_string(),
            timeout: Duration::from_secs(10).into(),
        }
    }
}

impl Default for SchemasKafkaConfig {
    fn default() -> SchemasKafkaConfig {
        SchemasKafkaConfig {
            group_id: "query_api".to_string(),
            topic: "schemas".to_string(),
        }
    }
}

fn deserialize_kafka_timeout<'de, D>(deserializer: D) -> Result<Timeout, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match u64::deserialize(deserializer)? {
        0 => Timeout::Never,
        t => Duration::from_millis(t).into(),
    })
}
