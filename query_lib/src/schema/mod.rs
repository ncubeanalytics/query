//! Schema definition related logic, task and structs.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use rdkafka::{
    consumer::{Consumer, StreamConsumer},
    error::KafkaResult,
    message::{BorrowedMessage, Message},
    ClientConfig,
};
use reqwest_middleware::ClientBuilder;
use reqwest_retry::{policies::ExponentialBackoff, RetryTransientMiddleware};
use serde::{Deserialize, Serialize};
use tokio::{
    select,
    sync::{mpsc, oneshot},
    task::{self, JoinHandle},
};
use tracing::{debug, error, error_span, info, warn};

use crate::config::{LibrdkafkaConfig, SchemaTrackerConfig};

pub mod error;

use error::{Error, Result, SchemaServiceError};

const SCHEMA_HASHMAP_INITIAL_CAPACITY: usize = 128;
const CHAN_CAP: usize = 512;

#[derive(Debug, Deserialize)]
pub struct Schema {
    pub key: String,
    pub tenant_id: i32,
    pub revision: Revision,
}

#[derive(Debug, Deserialize)]
struct RevisionRaw {
    revision: u32,
    fields: Vec<Field>,
}

#[derive(Debug, Deserialize)]
#[serde(from = "RevisionRaw")]
pub struct Revision {
    pub revision: u32,
    pub fields: HashMap<String, Field>,
}

impl From<RevisionRaw> for Revision {
    fn from(rr: RevisionRaw) -> Revision {
        let mut fields = HashMap::with_capacity(rr.fields.len());

        for field in rr.fields.into_iter() {
            fields.insert(field.name.clone(), field);
        }

        Revision {
            revision: rr.revision,
            fields,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Field {
    pub name: String,
    pub data_type: DataType,
    pub required: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DataType {
    Boolean,
    Number,
    Text,
    Timestamp,
    Object,
    Array,
}

impl fmt::Display for DataType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use DataType::*;

        match self {
            Boolean => write!(f, "boolean"),
            Number => write!(f, "number"),
            Text => write!(f, "text"),
            Timestamp => write!(f, "timestamp"),
            Object => write!(f, "object"),
            Array => write!(f, "array"),
        }
    }
}

/// Handler for task that handles in-memory schema definitions.
#[derive(Debug)]
pub struct SchemaTracker {
    handle: JoinHandle<()>,
    cmd_tx: mpsc::Sender<TaskCmd>,
}

mod librdkafka_config {
    pub const GROUP_ID: &str = "group.id";
    pub const AUTO_OFFSET_RESET: &str = "auto.offset.reset";
}

const AUTO_OFFSET_RESET_LATEST: &str = "latest";

impl SchemaTracker {
    const KAFKA_SCHEMA_CONSUMER_GROUP_PREFIX: &'static str = "ncube_query_schema_consumer_";

    fn create_schema_consumer_config(librdkafka: &LibrdkafkaConfig) -> ClientConfig {
        let mut config = ClientConfig::new();

        for (key, value) in &librdkafka.config {
            config.set(key, value);
        }
        if let Some(sasl_password_path) = &librdkafka.secrets.sasl_password_path {
            let content = std::fs::read_to_string(sasl_password_path).unwrap();
            config.set("sasl.password", content);
        }
        // configure group.id to a unique random identifier, making sure this is an exclusive
        // consumer group not shared with any other consumer
        let group_id =
            Self::KAFKA_SCHEMA_CONSUMER_GROUP_PREFIX.to_owned() + &uuid::Uuid::new_v4().to_string();
        if let Some(conf_group_id) = config.get(librdkafka_config::GROUP_ID) {
            warn!(
                "Librdkafka configuration property '{}' cannot be set to '{}' and will be overriden with '{}'",
                librdkafka_config::GROUP_ID, conf_group_id, group_id);
        }
        config.set(librdkafka_config::GROUP_ID, group_id);

        // configure auto.offset.reset to latest, we will grab all schemas from the schema service
        // and pick up later additions from kafka
        if let Some(conf_auto_offset_reset) = config.get(librdkafka_config::AUTO_OFFSET_RESET) {
            if conf_auto_offset_reset != AUTO_OFFSET_RESET_LATEST {
                warn!(
                    "Librdkafka configuration property '{}' cannot be set to '{}' and will be overriden with '{}'",
                    librdkafka_config::AUTO_OFFSET_RESET, conf_auto_offset_reset, AUTO_OFFSET_RESET_LATEST);
            }
        }
        config.set(
            librdkafka_config::AUTO_OFFSET_RESET,
            AUTO_OFFSET_RESET_LATEST,
        );
        config
    }

    pub async fn start(schema_config: &SchemaTrackerConfig) -> Result<SchemaTracker> {
        // create kafka schema definition consumer
        let consumer_config = Self::create_schema_consumer_config(&schema_config.librdkafka);
        debug!(?consumer_config, "Kafka schema consumer config");
        let consumer = consumer_config.create()?;

        let (cmd_tx, cmd_rx) = mpsc::channel(CHAN_CAP);
        let (startup_status_tx, startup_status_rx) = oneshot::channel();

        debug!(
            kafka = %schema_config
                .librdkafka
                .config
                .get("bootstrap.servers")
                .unwrap_or(&"<no bootstrap.servers specified>".to_owned()),
            group_id = %schema_config
                .librdkafka
                .config
                .get("group.id")
                .unwrap_or(&"<no group.id specified>".to_owned()),
            "Starting schema tracking, will connect to Kafka",
        );

        // start task
        let schema_service_url = schema_config.schema_service_url.clone();
        let topic = schema_config.topic.clone();
        let handle = task::spawn(async move {
            schema_tracker_task(
                consumer,
                &topic,
                cmd_rx,
                startup_status_tx,
                &schema_service_url,
            )
            .await
        });

        // return the error if task startup fails
        startup_status_rx
            .await
            .expect("Could not receive schema tracking task startup status")?;

        Ok(SchemaTracker { handle, cmd_tx })
    }

    pub async fn stop(self) -> Result<()> {
        debug!("Sending stop command to schema tracking task");

        self.cmd_tx
            .send(TaskCmd::Stop)
            .await
            .map_err(|_| Error::TaskClosed)?;

        if let Err(err) = self.handle.await {
            error!(%err, "Error joining schema tracking task");
        }

        info!("Schema tracking task stopped");

        Ok(())
    }

    pub async fn get(&self, schema_key: &str) -> Result<Option<Arc<Schema>>> {
        let (response_tx, response_rx) = oneshot::channel();

        self.cmd_tx
            .send(TaskCmd::Get {
                schema_key: schema_key.to_owned(),
                response_tx,
            })
            .await
            .map_err(|_| Error::TaskClosed)?;

        response_rx.await.map_err(|_| {
            // means that the task is somehow closed
            Error::TaskClosed
        })
    }
}

enum TaskCmd {
    Stop,
    Get {
        schema_key: String,
        response_tx: oneshot::Sender<Option<Arc<Schema>>>,
    },
}

#[derive(Debug, Deserialize)]
struct SchemaQueryResult {
    items: Vec<Schema>,
}

async fn query_schemas(
    schema_service_url: &str,
) -> std::result::Result<SchemaQueryResult, SchemaServiceError> {
    let retry_policy = ExponentialBackoff::builder()
        .base(2)
        .retry_bounds(Duration::from_secs(1), Duration::from_secs(60))
        .build_with_total_retry_duration(Duration::from_secs(5 * 60));
    let http_client = ClientBuilder::new(reqwest::Client::new())
        .with(RetryTransientMiddleware::new_with_policy(retry_policy))
        .build();
    let mut url = schema_service_url.to_owned();
    url.push_str("/schema?include_fields&include_draft_only=false");
    let res = http_client.get(url).send().await?;

    let status = res.status();

    if status.is_client_error() || status.is_server_error() {
        let error_response = res.text().await;
        let error_content = match error_response {
            Ok(error_response) => error_response,
            Err(e) => e.to_string(),
        };
        return Err(SchemaServiceError::HttpStatus {
            status,
            content: error_content,
        });
    }
    res.json::<SchemaQueryResult>()
        .await
        .map_err(SchemaServiceError::Parse)
}

/// The task will first load all available schema definitions from the schema service, and listen
/// for additional schemas from kafka.
/// Once all schemas are loaded a signal will be sent through the oneshot
/// startup status channel.
async fn schema_tracker_task(
    consumer: StreamConsumer,
    schema_topic: &str,
    mut cmd_rx: mpsc::Receiver<TaskCmd>,
    startup_status_tx: oneshot::Sender<Result<()>>,
    schema_service_url: &str,
) {
    let log_span = error_span!("schema_tracker_task");
    let _span_guard = log_span.enter();

    info!("Starting schema definition tracker");

    // HashMap that will hold all schema definitions.
    let mut schemas = HashMap::with_capacity(SCHEMA_HASHMAP_INITIAL_CAPACITY);

    if let Err(err) = consumer.subscribe(&[schema_topic]) {
        error!(%err, "Error on subscribing to schema topic");

        startup_status_tx
            .send(Err(err.into()))
            .expect("Could not send startup error from schema tracking task");

        return;
    }

    debug!(%schema_service_url, "Loading schema definitions from schema service");
    match query_schemas(schema_service_url).await {
        Ok(result) => {
            debug!(
                "Retrieved {} schemas from schema service",
                result.items.len()
            );
            for schema in result.items {
                schemas.insert(schema.key.clone(), Arc::new(schema));
            }
        }
        Err(e) => {
            error!(%e, "Error retrieving schemas from schema service");
            startup_status_tx
                .send(Err(Error::from(e)))
                .expect("Could not send startup error from schema tracking task");
            return;
        }
    }

    info!("Loaded {} schema definitions", schemas.len());

    let mut schema_stream = consumer.stream();

    // notify that startup was successful
    startup_status_tx
        .send(Ok(()))
        .expect("Could not send startup success signal from schema tracking task");

    loop {
        select! {
            // handle new schema definitions
            Some(msg) = schema_stream.next() => if let Err(err) = handle_new_schema_msg(msg, &mut schemas) {
                error!(%err, "Error handling new schema definition msg");
            },

            // handle commands
            cmd = cmd_rx.recv() => match cmd {
                Some(TaskCmd::Get{schema_key, response_tx}) => {
                    if response_tx.send(schemas.get(&schema_key).cloned()).is_err() {
                        error!(%schema_key, "Could not send get schema response through oneshot channel");
                    }
                }

                Some(TaskCmd::Stop) => {
                    debug!("Received stop command");
                    return;
                }

                None => {
                    // XXX: this appears to run when some other thread panics, e.g. when initializing
                    // and postgres init panics. figure out why and if it makes sense
                    error!("Received None command. Doing nothing");
                }
            }
        }
    }
}

fn handle_new_schema_msg(
    msg: KafkaResult<BorrowedMessage<'_>>,
    schemas: &mut HashMap<String, Arc<Schema>>,
) -> Result<()> {
    let msg = msg?;

    let log_span = error_span!(
        "add_new_schema_definition",
        partition = %msg.partition(),
        offset = %msg.offset()
    );

    let _span_guard = log_span.enter();

    let schema = schema_from_message(&msg)?;
    let schema_key = schema.key.clone();
    schemas.insert(schema_key.clone(), Arc::new(schema));
    debug!(%schema_key, "Added schema definition");

    Ok(())
}

fn schema_from_message(msg: &BorrowedMessage<'_>) -> Result<Schema> {
    let data = msg.payload().ok_or_else(|| Error::no_payload(msg))?;
    Ok(serde_json::from_slice(data)?)
}
