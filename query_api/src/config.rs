use std::net::{SocketAddr, ToSocketAddrs};

use serde::Deserialize;

use lib::config::SchemaTrackerConfig;

use common::{config::CommonConfig, logging::LoggingConfig};

#[derive(Debug, Deserialize)]
pub struct AzureDWConfig {
    pub ado_connection_string: String,
    pub connection_pool_size: u32,
}

#[derive(Debug, Deserialize)]
pub enum OlapEngine {
    #[serde(rename = "azure_dw")]
    AzureDW(AzureDWConfig),
    #[serde(rename = "clickhouse")]
    ClickHouse(ClickhouseConfig),
}

impl Default for OlapEngine {
    fn default() -> OlapEngine {
        OlapEngine::AzureDW(AzureDWConfig {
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
    pub http: HTTPConfig,
    pub olap_engine: OlapEngine,
    pub schema_table: Vec<SchemaTable>,
}

impl CommonConfig for Config {
    const ENV_CONFIG: &'static str = "NCUBE_QUERY_API_CONFIG";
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
