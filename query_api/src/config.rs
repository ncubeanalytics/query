use std::net::{SocketAddr, ToSocketAddrs};

use serde::Deserialize;

use lib::config::SchemaTrackerConfig;

use common::{config::CommonConfig, logging::LoggingConfig};

#[derive(Debug, Clone, Deserialize)]
pub struct AzureDWConfig {
    pub ado_connection_string: String,
    pub connection_pool_size: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub enum OlapEngineConfig {
    #[serde(rename = "azure_dw")]
    AzureDW(AzureDWConfig),
    #[serde(rename = "clickhouse")]
    ClickHouse(ClickhouseConfig),
}

impl Default for OlapEngineConfig {
    fn default() -> Self {
        Self::AzureDW(AzureDWConfig {
            ado_connection_string: "".to_owned(),
            connection_pool_size: 10,
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct SchemaTable {
    pub schema_id: i32,
    pub table: String,
}

#[derive(Debug, Default, Deserialize)]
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
    pub password: Option<String>,
}

impl Default for ClickhouseConfig {
    fn default() -> Self {
        Self {
            host: "localhost".to_string(),
            port: 18123,
            database: "default".to_string(),
            user: None,
            password: None,
        }
    }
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
            http_address: "localhost:9000".to_socket_addrs().unwrap().next().unwrap(),
            default_tenant_id: None,
        }
    }
}
