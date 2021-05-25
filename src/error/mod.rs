use std::error::Error as StdError;
use std::fmt;
use std::io::Error as IOError;

use json::JsonError;
use rdkafka::{
    error::KafkaError,
    message::{BorrowedMessage, Message},
};
use reqwest::Error as ReqError;
use serde_json::Error as SerdeJsonError;

use common::config::ConfigError;
use common::logging::LoggingError;

mod validation;

pub use validation::*;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Config(ConfigError),
    Logging(LoggingError),
    IO(IOError),
    Kafka(KafkaError),
    SerdeJSON(SerdeJsonError),
    JSON(JsonError),
    KafkaMessageNoPayload {
        topic: String,
        partition: i32,
        offset: i64,
    },
    ClickhouseHTTP {
        details: String,
    },
    Reqwest(ReqError),
    Validation(ValidationError),
    ValidationList(Vec<ValidationError>),
    SchemaStreamNone,
    /// Used when the schema tracking task is closed before receiving a stop
    /// command.
    SchemasTaskClosed,
    /// Internal server errors sent to users.
    Internal,
}

impl Error {
    pub fn no_payload(msg: &BorrowedMessage<'_>) -> Error {
        Error::KafkaMessageNoPayload {
            topic: msg.topic().to_string(),
            partition: msg.partition(),
            offset: msg.offset(),
        }
    }

    pub fn ch_http(details: &str) -> Error {
        Error::ClickhouseHTTP {
            details: details.to_string(),
        }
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
            JSON(e) => write!(f, "JSON Error: {}", e),
            KafkaMessageNoPayload {
                topic,
                partition,
                offset,
            } => write!(
                f,
                "Kafka message from topic {}, partition {}, offset {} has no payload",
                topic, partition, offset,
            ),
            ClickhouseHTTP { details } => write!(f, "Clickhouse HTTP client error: {}", details),
            Reqwest(e) => write!(f, "Reqwest error: {}", e),
            Validation(e) => write!(f, "Validation error: {}", e),
            ValidationList(e) => {
                write!(f, "Validation errors: ")?;
                for err in e {
                    write!(f, "{}; ", err)?;
                }
                Ok(())
            }

            SchemaStreamNone => write!(f, "Schema definition stream returned None"),
            SchemasTaskClosed => write!(f, "Schema tracking task stopped without a stop command"),
            Internal => write!(f, "Internal server error"),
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
            JSON(e) => Some(e),
            KafkaMessageNoPayload { .. } => None,
            ClickhouseHTTP { .. } => None,
            Reqwest(e) => Some(e),
            Validation(e) => Some(e),
            ValidationList(_) => None,
            SchemaStreamNone => None,
            SchemasTaskClosed => None,
            Internal => None,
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
        Error::JSON(e)
    }
}

impl From<ReqError> for Error {
    fn from(e: ReqError) -> Error {
        Error::Reqwest(e)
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
