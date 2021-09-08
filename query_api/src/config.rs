use std::net::{SocketAddr, ToSocketAddrs};
use std::time::Duration;

use rdkafka::util::Timeout;
use serde::{Deserialize, Deserializer};

use common::{config::CommonConfig, logging::LoggingConfig};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    pub logging: LoggingConfig,
    pub kafka: KafkaConfig,
    pub schemas: SchemasKafkaConfig,
    pub clickhouse: ClickhouseConfig,
    pub http: HTTPConfig,
}

impl CommonConfig for Config {
    const ENV_CONFIG: &'static str = "NCUBE_QUERY_CONFIG";
}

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

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct ClickhouseConfig {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: Option<String>,
    pub password: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct HTTPConfig {
    pub address: SocketAddr,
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

impl Default for ClickhouseConfig {
    fn default() -> ClickhouseConfig {
        ClickhouseConfig {
            host: "localhost".to_string(),
            port: 18123,
            database: "default".to_string(),
            user: None,
            password: None,
        }
    }
}

impl Default for HTTPConfig {
    fn default() -> HTTPConfig {
        HTTPConfig {
            address: "localhost:9000".to_socket_addrs().unwrap().next().unwrap(),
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
