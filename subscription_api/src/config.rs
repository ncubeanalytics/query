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
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            address: ([127, 0, 0, 1], 9001).into(),
            default_tenant_id: 1,
            run_db_migrations_on_start: true,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct PostgresConfig {
    pub user: String,
    pub password_path: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    pub db: String,
    pub application_name: Option<String>,
}

impl Default for PostgresConfig {
    fn default() -> PostgresConfig {
        PostgresConfig {
            user: "query_subscription".to_owned(),
            password_path: None,
            host: "localhost".to_owned(),
            port: Some(15432),
            db: "query_subscription".to_owned(),
            application_name: Some("ncube_query_subscription_service".to_owned()),
        }
    }
}
