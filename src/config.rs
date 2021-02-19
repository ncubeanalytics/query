use std::time::Duration;

use rdkafka::util::Timeout;
use serde::{Deserialize, Deserializer};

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
    pub schemas_topic: String,
    /// Timeout to use for Kafka broker interactions, in ms. 0 => never timeout
    #[serde(deserialize_with = "deserialize_kafka_timeout")]
    pub timeout: Timeout,
}

impl Default for KafkaConfig {
    fn default() -> KafkaConfig {
        KafkaConfig {
            servers: "127.0.0.1".to_string(),
            schemas_group_id: "query_api".to_string(),
            schemas_topic: "schemas".to_string(),

            timeout: Duration::from_secs(10).into(),
        }
    }
}

//fn deserialize_kafka_timeout()
fn deserialize_kafka_timeout<'de, D>(deserializer: D) -> Result<Timeout, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match u64::deserialize(deserializer)? {
        0 => Timeout::Never,
        t => Duration::from_millis(t).into(),
    })
}
