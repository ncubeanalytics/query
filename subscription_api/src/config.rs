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
    pub postgres: PostgresConfig,
    pub subscriptions: SubscriptionsConfig,
}

impl CommonConfig for Config {
    const ENV_CONFIG: &'static str = "NCUBE_SUBSCRIPTION_API_CONFIG";
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct SubscriptionsConfig {
    pub default_tenant_id: Option<i32>,
}

impl Default for SubscriptionsConfig {
    fn default() -> SubscriptionsConfig {
        SubscriptionsConfig {
            default_tenant_id: None,
        }
    }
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

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct PostgresConfig {
    pub user: String,
    pub password: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    pub db: String,
}

impl Default for PostgresConfig {
    fn default() -> PostgresConfig {
        PostgresConfig {
            user: "subscription".to_string(),
            password: Some("postgres".to_string()),
            host: "localhost".to_string(),
            port: Some(15432),
            db: "subscription_dev".to_string(),
        }
    }
}
