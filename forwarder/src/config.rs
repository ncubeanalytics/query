use serde::Deserialize;

use common::{config::CommonConfig, logging::LoggingConfig};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    logging: LoggingConfig,
    subscriptions: SubscriptionsConfig,
    postgres: PostgresConfig,
}

impl CommonConfig for Config {
    const ENV_CONFIG: &'static str = "NCUBE_FORWARDER_CONFIG";
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct SubscriptionsConfig {
    /// How often to poll the DB for subscription updates, in ms.
    pub poll_interval: u64,
    /// How often to send subscription progress batches to the DB, in ms.
    pub save_progress_interval: u64,
}

impl Default for SubscriptionsConfig {
    fn default() -> SubscriptionsConfig {
        SubscriptionsConfig {
            poll_interval: 1000,
            save_progress_interval: 100,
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
