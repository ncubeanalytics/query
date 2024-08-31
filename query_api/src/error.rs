use std::error::Error as StdError;
use std::fmt;
use std::io::Error as IOError;

use json::JsonError;
use rdkafka::error::KafkaError;
use reqwest::{Error as ReqError, StatusCode};
use serde_json::Error as SerdeJsonError;

use lib::schema::error::Error as SchemaError;
use lib::validate::error::*;

use crate::olap::impls::{adw::AzureDWError, spark::SparkError};
use common::config::ConfigError;
use common::logging::LoggingError;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Config(ConfigError),
    Logging(LoggingError),
    IO(IOError),
    Kafka(KafkaError),
    SerdeJSON(SerdeJsonError),
    Json(JsonError),
    Schema(SchemaError),
    /// Errors related to initializing clickhouse HTTP client.
    ClickhouseHttp {
        details: String,
    },
    Reqwest(ReqError),
    /// Error used when clickhouse http query requests return an error status
    /// code.
    BadClickhouseHttpQuery {
        status: StatusCode,
        details: String,
    },
    AzureDWError(AzureDWError),
    SparkError(SparkError),
    Validation(ValidationError),
    ValidationList(Vec<ValidationError>),
    /// Used when the list of extended queries does not contain at least 1 (the
    /// main) query.
    NoExtendedMainQuery,
}

impl Error {
    pub fn ch_http(details: &str) -> Error {
        Error::ClickhouseHttp {
            details: details.to_string(),
        }
    }

    pub fn bad_clickhouse_query(status: StatusCode, details: String) -> Error {
        Error::BadClickhouseHttpQuery { status, details }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Error::*;

        match self {
            Config(e) => write!(f, "Config error: {}", e),
            Logging(e) => write!(f, "Logging error: {}", e),
            IO(e) => write!(f, "IO error: {}", e),
            Kafka(e) => write!(f, "Kafka error: {}", e),
            SerdeJSON(e) => write!(f, "Error deserializing JSON with serde: {}", e),
            Json(e) => write!(f, "JSON Error: {}", e),
            Schema(e) => write!(f, "Schema tracker error: {}", e),
            ClickhouseHttp { details } => write!(f, "Clickhouse HTTP client error: {}", details),
            Reqwest(e) => write!(f, "Reqwest error: {}", e),
            BadClickhouseHttpQuery { status, details } => write!(
                f,
                "Received error status code from clickhouse HTTP query request: {}. Details: {}",
                status, details
            ),
            AzureDWError(e) => write!(f, "Azure DW error: {}", e),
            SparkError(e) => write!(f, "Spark error: {}", e),
            Validation(e) => write!(f, "Validation error: {}", e),
            ValidationList(e) => {
                write!(f, "Validation errors: ")?;
                for err in e {
                    write!(f, "{}; ", err)?;
                }
                Ok(())
            }

            NoExtendedMainQuery => write!(f, "Extended query list does not contain the main query"),
        }
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        use Error::*;

        match self {
            Config(e) => Some(e),
            Logging(e) => Some(e),
            IO(e) => Some(e),
            Kafka(e) => Some(e),
            SerdeJSON(e) => Some(e),
            Json(e) => Some(e),
            Schema(e) => Some(e),
            ClickhouseHttp { .. } => None,
            Reqwest(e) => Some(e),
            BadClickhouseHttpQuery { .. } => None,
            AzureDWError(e) => Some(e),
            SparkError(e) => Some(e),
            Validation(e) => Some(e),
            ValidationList(_) => None,
            NoExtendedMainQuery => None,
        }
    }
}

impl From<ConfigError> for Error {
    fn from(e: ConfigError) -> Error {
        Error::Config(e)
    }
}

impl From<LoggingError> for Error {
    fn from(e: LoggingError) -> Error {
        Error::Logging(e)
    }
}

impl From<IOError> for Error {
    fn from(e: IOError) -> Error {
        Error::IO(e)
    }
}

impl From<KafkaError> for Error {
    fn from(e: KafkaError) -> Error {
        Error::Kafka(e)
    }
}

impl From<SerdeJsonError> for Error {
    fn from(e: SerdeJsonError) -> Error {
        Error::SerdeJSON(e)
    }
}

impl From<JsonError> for Error {
    fn from(e: JsonError) -> Error {
        Error::Json(e)
    }
}

impl From<SchemaError> for Error {
    fn from(e: SchemaError) -> Error {
        Error::Schema(e)
    }
}

impl From<ReqError> for Error {
    fn from(e: ReqError) -> Error {
        Error::Reqwest(e)
    }
}

impl From<AzureDWError> for Error {
    fn from(e: AzureDWError) -> Error {
        Error::AzureDWError(e)
    }
}

impl From<SparkError> for Error {
    fn from(e: SparkError) -> Error {
        Error::SparkError(e)
    }
}

impl From<ValidationError> for Error {
    fn from(e: ValidationError) -> Error {
        Error::Validation(e)
    }
}

impl From<Vec<ValidationError>> for Error {
    fn from(e: Vec<ValidationError>) -> Error {
        Error::ValidationList(e)
    }
}
