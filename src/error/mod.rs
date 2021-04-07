use std::error::Error as StdError;
use std::fmt;

use rdkafka::{
    error::KafkaError,
    message::{BorrowedMessage, Message},
};
use reqwest::Error as ReqError;
use serde_json::Error as JSONError;

mod validation;

pub use validation::*;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Kafka(KafkaError),
    JSON(JSONError),
    KafkaMessageNoPayload {
        topic: String,
        partition: i32,
        offset: i64,
    },
    ClickhouseHTTP {
        details: String,
    },
    Reqwest(ReqError),
    SchemaStreamNone,
    /// Used when the schema tracking task is closed before receiving a stop
    /// command.
    SchemasTaskClosed,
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
            Kafka(e) => write!(f, "Kafka error: {}", e),
            JSON(e) => write!(f, "Error deserializing JSON: {}", e),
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
            SchemaStreamNone => write!(f, "Schema definition stream returned None"),
            SchemasTaskClosed => write!(f, "Schema tracking task stopped without a stop command"),
        }
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        use Error::*;

        match self {
            Kafka(e) => Some(e),
            JSON(e) => Some(e),
            KafkaMessageNoPayload { .. } => None,
            ClickhouseHTTP { .. } => None,
            Reqwest(e) => Some(e),
            SchemaStreamNone => None,
            SchemasTaskClosed => None,
        }
    }
}

impl From<KafkaError> for Error {
    fn from(e: KafkaError) -> Error {
        Error::Kafka(e)
    }
}

impl From<JSONError> for Error {
    fn from(e: JSONError) -> Error {
        Error::JSON(e)
    }
}

impl From<ReqError> for Error {
    fn from(e: ReqError) -> Error {
        Error::Reqwest(e)
    }
}
