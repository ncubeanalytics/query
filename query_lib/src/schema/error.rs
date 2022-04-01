use std::error::Error as StdError;
use std::fmt;

use rdkafka::{
    error::KafkaError,
    message::{BorrowedMessage, Message},
};
use serde_json::Error as SerdeJsonError;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum SchemaServiceError {
    Network(reqwest_middleware::Error),
    HttpStatus {
        status: reqwest::StatusCode,
        content: String,
    },
    Parse(reqwest::Error),
}

impl From<reqwest_middleware::Error> for SchemaServiceError {
    fn from(e: reqwest_middleware::Error) -> Self {
        Self::Network(e)
    }
}

impl From<reqwest::Error> for SchemaServiceError {
    fn from(e: reqwest::Error) -> Self {
        Self::Parse(e)
    }
}

impl fmt::Display for SchemaServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(e) => write!(f, "Network error: {}", e),
            Self::HttpStatus { status, content } => {
                write!(f, "Server error: status: {}, content: {}", status, content)
            }
            Self::Parse(e) => write!(f, "Parse error: {}", e),
        }
    }
}

impl StdError for SchemaServiceError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Network(e) => Some(e),
            Self::HttpStatus { .. } => None,
            Self::Parse(e) => Some(e),
        }
    }
}

#[derive(Debug)]
pub enum Error {
    Kafka(KafkaError),
    SerdeJSON(SerdeJsonError),
    KafkaMessageNoPayload {
        topic: String,
        partition: i32,
        offset: i64,
    },
    /// Used when the schema tracking task is closed before receiving a stop
    /// command.
    TaskClosed,
    SchemaServiceError(SchemaServiceError),
}

impl Error {
    pub fn no_payload(msg: &BorrowedMessage<'_>) -> Error {
        Error::KafkaMessageNoPayload {
            topic: msg.topic().to_string(),
            partition: msg.partition(),
            offset: msg.offset(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Error::*;

        match self {
            Kafka(e) => write!(f, "Kafka error: {}", e),
            SerdeJSON(e) => write!(f, "Error deserializing JSON with serde: {}", e),
            KafkaMessageNoPayload {
                topic,
                partition,
                offset,
            } => write!(
                f,
                "Kafka message from topic {}, partition {}, offset {} has no payload",
                topic, partition, offset
            ),
            TaskClosed => write!(f, "Schema tracking task stopped without a stop command"),
            SchemaServiceError(e) => write!(f, "Schema service error: {}", e),
        }
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        use Error::*;

        match self {
            Kafka(e) => Some(e),
            SerdeJSON(e) => Some(e),
            KafkaMessageNoPayload { .. } => None,
            TaskClosed => None,
            SchemaServiceError(e) => Some(e),
        }
    }
}

impl From<KafkaError> for Error {
    fn from(e: KafkaError) -> Self {
        Self::Kafka(e)
    }
}

impl From<SerdeJsonError> for Error {
    fn from(e: SerdeJsonError) -> Self {
        Self::SerdeJSON(e)
    }
}

impl From<SchemaServiceError> for Error {
    fn from(e: SchemaServiceError) -> Self {
        Self::SchemaServiceError(e)
    }
}
