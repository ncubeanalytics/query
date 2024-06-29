use std::net::SocketAddr;

use serde::Deserialize;

use lib::config::SchemaTrackerConfig;

use common::{config::CommonConfig, logging::LoggingConfig};

#[derive(Debug, Clone, Deserialize)]
pub struct AzureDWConfig {
    pub ado_connection_string_path: String,
    #[serde(default = "default_azure_dw_connection_pool_size")]
    pub connection_pool_size: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub enum OlapEngineConfig {
    #[serde(rename = "azure_dw")]
    AzureDW(AzureDWConfig),
    #[serde(rename = "clickhouse")]
    ClickHouse(ClickhouseConfig),
    #[serde(rename = "spark")]
    Spark(SparkConfig),
}

#[derive(Debug, Deserialize)]
pub struct SchemaTable {
    pub schema_key: String,
    pub table: String,
}

#[derive(Debug, Deserialize)]
pub struct Config {
    pub logging: LoggingConfig,
    pub schema_tracker: SchemaTrackerConfig,
    pub service: ServiceConfig,
    pub olap_engine: OlapEngineConfig,
    pub schema_table: Vec<SchemaTable>,
}

impl CommonConfig for Config {
    const CMD_NAME: &'static str = "queryd";
    const DEFAULT_CONFIG_PATH: &'static str = "/etc/ncube/query.toml";
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ClickhouseConfig {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: Option<String>,
    pub password_path: Option<String>,
}

impl Default for ClickhouseConfig {
    fn default() -> Self {
        Self {
            host: "localhost".to_string(),
            port: 18123,
            database: "default".to_string(),
            user: None,
            password_path: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SparkConfig {
    /// Name of the ODBC configured driver.
    pub driver: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ServiceConfig {
    #[serde(default = "default_address")]
    pub address: SocketAddr,
    #[serde(default = "default_tenant_id")]
    pub default_tenant_id: i32,
}

const fn default_tenant_id() -> i32 {
    1
}

fn default_address() -> SocketAddr {
    ([127, 0, 0, 1], 9000).into()
}

const fn default_azure_dw_connection_pool_size() -> usize {
    10
}
