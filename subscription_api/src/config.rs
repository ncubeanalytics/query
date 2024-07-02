use std::net::SocketAddr;

use serde::Deserialize;

use lib::config::SchemaTrackerConfig;

use common::{config::CommonConfig, logging::LoggingConfig};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    pub logging: LoggingConfig,
    pub schema_tracker: SchemaTrackerConfig,
    pub service: ServiceConfig,
    pub postgres: PostgresConfig,
}

impl CommonConfig for Config {
    const CMD_NAME: &'static str = "subscriptiond";
    const DEFAULT_CONFIG_PATH: &'static str = "/etc/ncube/subscription.toml";
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct ServiceConfig {
    pub http_address: SocketAddr,
    pub default_tenant_id: Option<i32>,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            http_address: ([127, 0, 0, 1], 9000).into(),
            default_tenant_id: None,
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
