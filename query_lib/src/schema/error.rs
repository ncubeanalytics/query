use std::error::Error as StdError;
use std::fmt;

use rdkafka::{
    error::KafkaError,
    message::{BorrowedMessage, Message},
};
use serde_json::Error as SerdeJsonError;

pub type Result<T> = std::result::Result<T, Error>;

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
        }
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
