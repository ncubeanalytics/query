use std::net::{SocketAddr, ToSocketAddrs};

use serde::Deserialize;

use lib::config::{KafkaConfig, SchemasKafkaConfig};

use common::{config::CommonConfig, logging::LoggingConfig};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    pub logging: LoggingConfig,
    pub kafka: KafkaConfig,
    pub schemas: SchemasKafkaConfig,
    pub http: HTTPConfig,
}

impl CommonConfig for Config {
    const ENV_CONFIG: &'static str = "NCUBE_SUBSCRIPTION_API_CONFIG";
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct HTTPConfig {
    pub address: SocketAddr,
}

impl Default for HTTPConfig {
    fn default() -> HTTPConfig {
        HTTPConfig {
            address: "localhost:9000".to_socket_addrs().unwrap().next().unwrap(),
        }
    }
}
