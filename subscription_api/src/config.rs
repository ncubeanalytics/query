use std::net::SocketAddr;

use serde::Deserialize;

use lib::config::SchemaTrackerConfig;

use common::{config::CommonConfig, logging::LoggingConfig};

#[derive(Debug, Deserialize)]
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
    pub address: SocketAddr,
    pub default_tenant_id: i32,
    pub run_db_migrations_on_start: bool,
    pub keepalive_seconds: u64,
    pub num_workers: usize,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            address: ([127, 0, 0, 1], 9001).into(),
            default_tenant_id: 1,
            run_db_migrations_on_start: true,
            keepalive_seconds: 300,
            num_workers: num_cpus::get_physical(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct PostgresConfigPath {
    pub uri_path: String,
}

#[derive(Debug, Deserialize)]
#[serde(from = "PostgresConfigPath")]
pub struct PostgresConfig {
    pub uri: String,
}

impl From<PostgresConfigPath> for PostgresConfig {
    fn from(c: PostgresConfigPath) -> PostgresConfig {
        PostgresConfig {
            uri: std::fs::read_to_string(&c.uri_path)
                .expect(&format!("Failed to read '{}'", c.uri_path)),
        }
    }
}
