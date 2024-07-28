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
    pub odbc_connection_string: String,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct ServiceConfig {
    pub address: SocketAddr,
    pub default_tenant_id: i32,
    pub keepalive_seconds: u64,
    pub num_workers: usize,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            address: ([127, 0, 0, 1], 9000).into(),
            default_tenant_id: 1,
            keepalive_seconds: 300,
            num_workers: num_cpus::get_physical(),
        }
    }
}

const fn default_azure_dw_connection_pool_size() -> usize {
    10
}
