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
    topic_partition_list::{Offset, TopicPartitionList},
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
use tracing::{debug, error, error_span, info, trace, warn};

use crate::config::SchemaTrackerConfig;

pub mod error;

use error::{Error, Result, SchemaServiceError};

const KAFKA_UNMANAGED_GROUP: &str = "_unmanaged_group";
const CHAN_CAP: usize = 512;

/// Schema data, in the format sent by schema_push.
#[derive(Debug, Deserialize)]
struct SchemaRaw {
    id: i32,
    tenant_id: i32,
    revisions: Vec<Revision>,
}

/// Schema data, using a HashMap to store revisions for faster access.
#[derive(Debug, Deserialize)]
#[serde(from = "SchemaRaw")]
pub struct Schema {
    pub id: i32,
    pub tenant_id: i32,
    pub revisions: HashMap<u32, Revision>,
    pub latest_revision: u32,
}

impl Schema {
    /// Return the full latest revision, not just the latest revision number
    /// found in `latest_revision`.
    pub fn latest_rev(&self) -> Option<&Revision> {
        self.revisions.get(&self.latest_revision)
    }
}

impl From<SchemaRaw> for Schema {
    fn from(sr: SchemaRaw) -> Schema {
        let mut revisions = HashMap::with_capacity(sr.revisions.len());

        let mut latest_revision = 0;

        for revision in sr.revisions {
            if revision.revision > latest_revision {
                latest_revision = revision.revision;
            }

            revisions.insert(revision.revision, revision);
        }

        Schema {
            id: sr.id,
            tenant_id: sr.tenant_id,
            revisions,
            latest_revision,
        }
    }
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
}

impl fmt::Display for DataType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use DataType::*;

        match self {
            Boolean => write!(f, "boolean"),
            Number => write!(f, "number"),
            Text => write!(f, "text"),
            Timestamp => write!(f, "timestamp"),
        }
    }
}

/// Handler for task that handles in-memory schema definitions.
#[derive(Debug)]
pub struct SchemaTracker {
    handle: JoinHandle<()>,
    task_cmds: mpsc::Sender<TaskCmd>,
}

impl SchemaTracker {
    pub async fn start(schema_config: &SchemaTrackerConfig) -> Result<SchemaTracker> {
        // create kafka schema definition consumer
        let mut consumer_config = ClientConfig::new();

        for (key, value) in &schema_config.kafka.librdkafka_config {
            consumer_config.set(key, value);
        }

        // XXX: could allow overriding this with a warning
        consumer_config.set("enable.auto.commit", "false");
        // group.id is mandatory even though it is completely unused if no subscribe() or commit()
        // is called
        // https://github.com/edenhill/librdkafka/issues/593
        consumer_config.set("group.id", KAFKA_UNMANAGED_GROUP);

        let consumer = consumer_config.create()?;

        let (task_cmds, cmds_rx) = mpsc::channel(CHAN_CAP);
        let (startup_status_tx, startup_status_rx) = oneshot::channel();

        debug!(
            kafka = %schema_config.kafka
                .librdkafka_config
                .get("bootstrap.servers")
                .unwrap_or(&"<no bootstrap.servers specified>".to_owned()),
            group_id = %schema_config.kafka
                .librdkafka_config
                .get("group.id")
                .unwrap_or(&"<no group.id specified>".to_owned()),
            "Starting schema tracking, will connect to Kafka",
        );

        // start task
        let kafka_fetch_timeout_millis = schema_config.kafka.fetch_timeout_millis;
        let schema_service_url = schema_config.schema_service_url.clone();
        let topic = schema_config.topic.clone();
        let handle = task::spawn(async move {
            schema_tracker_task(
                consumer,
                &topic,
                kafka_fetch_timeout_millis,
                cmds_rx,
                startup_status_tx,
                schema_service_url.as_deref(),
            )
            .await
        });

        // return the error if task startup fails
        startup_status_rx
            .await
            .expect("Could not receive schema tracking task startup status")?;

        Ok(SchemaTracker { handle, task_cmds })
    }

    pub async fn stop(self) -> Result<()> {
        debug!("Sending stop command to schema tracking task");

        self.task_cmds
            .send(TaskCmd::Stop)
            .await
            .map_err(|_| Error::TaskClosed)?;

        if let Err(err) = self.handle.await {
            error!(%err, "Error joining schema tracking task");
        }

        info!("Schema tracking task stopped");

        Ok(())
    }

    pub async fn get(&self, schema_id: i32) -> Result<Option<Arc<Schema>>> {
        let (response, recv_response) = oneshot::channel();

        self.task_cmds
            .send(TaskCmd::Get {
                schema_id,
                response,
            })
            .await
            .map_err(|_| Error::TaskClosed)?;

        recv_response.await.map_err(|_| {
            // means that the task is somehow closed
            Error::TaskClosed
        })
    }
}

enum TaskCmd {
    Stop,
    Get {
        schema_id: i32,
        response: oneshot::Sender<Option<Arc<Schema>>>,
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
        .backoff_exponent(2)
        .retry_bounds(Duration::from_secs(1), Duration::from_secs(60))
        .build_with_total_retry_duration(Duration::from_secs(5 * 60));
    let http_client = ClientBuilder::new(reqwest::Client::new())
        .with(RetryTransientMiddleware::new_with_policy(retry_policy))
        .build();
    let mut url = schema_service_url.to_owned();
    url.push_str("/schema");
    let res = http_client.get(url).send().await?;

    let status = res.status();

    if status.is_client_error() || status.is_server_error() {
        let error_response = res.text().await;
        let error_content = match error_response {
            Ok(error_response) => error_response,
            Err(e) => format!("{}", e),
        };
        return Err(SchemaServiceError::HttpStatus {
            status,
            content: error_content,
        });
    }
    let data = res.json::<SchemaQueryResult>().await;
    match data {
        Err(e) => Err(SchemaServiceError::Parse(e)),
        Ok(data) => Ok(data),
    }
}

/// The task will first load all available schema definitions from Kafka.
/// Once all schemas are loaded a signal will be sent through the oneshot
/// startup status channel.
async fn schema_tracker_task(
    consumer: StreamConsumer,
    schema_topic: &str,
    fetch_timeout: Option<Duration>,
    mut cmds_rx: mpsc::Receiver<TaskCmd>,
    startup_status_tx: oneshot::Sender<Result<()>>,
    schema_service_url_to_bootstrap_from: Option<&str>,
) {
    let log_span = error_span!("schema_tracker_task");
    let _span_guard = log_span.enter();

    info!("Starting schema definition tracker");

    // HashMap that will hold all schema definitions.
    let mut schemas = HashMap::new();

    if let Some(schema_service_url) = schema_service_url_to_bootstrap_from {
        debug!(schema_service_url=%schema_service_url, "Loading initial schema definitions from schema service");
        match query_schemas(schema_service_url).await {
            Ok(result) => {
                debug!(
                    "Retrieved {} schemas from schema service",
                    result.items.len()
                );
                for schema in result.items {
                    schemas.insert(schema.id, Arc::new(schema));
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
    }

    debug!("Loading initial schema definitions from Kafka");

    // get high watermarks for schema topic to know how many schema definitions
    // we need to consume
    let (mut watermarks, assign_tpl) =
        match get_schemas_partitions(&consumer, schema_topic, fetch_timeout) {
            Ok(p) => p,
            Err(err) => {
                error!(%err, "Error fetching schemas topic details");
                startup_status_tx
                    .send(Err(err))
                    .expect("Could not send startup error from schema tracking task");
                return;
            }
        };

    if let Err(err) = consumer.assign(&assign_tpl) {
        error!(%err, "Error assigning schema topic partitions to consumer");
        startup_status_tx
            .send(Err(err.into()))
            .expect("Could not send startup error from schema tracking task");
        return;
    }

    schemas.reserve(schemas_cap(&watermarks));

    let mut schema_stream = consumer.stream();

    // consume schema definitions until all high watermarks are reached
    while !watermarks.is_empty() {
        let msg = match schema_stream.next().await {
            Some(Ok(m)) => m,
            Some(Err(err)) => {
                error!(%err, "Error on initial loading of all schema definitions");

                startup_status_tx
                    .send(Err(err.into()))
                    .expect("Could not send startup error from schema tracking task");

                return;
            }
            None => {
                error!("Received None from schema stream on initial loading of all schemas");

                return;
            }
        };

        let partition = msg.partition();
        let offset = msg.offset();

        if Some(offset + 1).as_ref() >= watermarks.get(&partition) {
            watermarks.remove(&partition);
        }

        let schema = match schema_from_message(&msg) {
            Ok(s) => s,
            Err(err) => {
                error!(
                    %err,
                    %partition,
                    %offset,
                    "Error parsing schema definition on initial loading of all schemas"
                );

                // continue with the other schemas
                continue;
            }
        };

        schemas.insert(schema.id, Arc::new(schema));
    }

    info!("Loaded all available schema definitions");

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
            cmd = cmds_rx.recv() => match cmd {
                Some(TaskCmd::Get{schema_id, response}) => {
                    if  response.send(schemas.get(&schema_id).cloned()).is_err() {
                        error!(%schema_id, "Could not send get schema response through oneshot channel");
                    }
                }

                Some(TaskCmd::Stop) => {
                    debug!("Received stop command");
                    return;
                }

                None => {
                    error!("Received None command. Doing nothing");
                }
            }
        }
    }
}

/// Returns a hash map of partition numbers to high watermarks and a list of
/// topic partitions to use for consumer assignment.
fn get_schemas_partitions(
    consumer: &StreamConsumer,
    schema_topic: &str,
    fetch_timeout: Option<Duration>,
) -> Result<(HashMap<i32, i64>, TopicPartitionList)> {
    let log_span = error_span!("get_schemas_watermarks", schemas_topic = schema_topic);
    let _span_guard = log_span.enter();

    debug!("Fetching watermarks for schema topic");

    // XXX: fetch_timeout is bogus, should not crash the whole thing because of a timeout
    // it should instead retry after a timeout
    let metadata = consumer.fetch_metadata(Some(schema_topic), fetch_timeout)?;
    let partitions = match metadata.topics().first() {
        Some(topic) => topic.partitions(),
        None => {
            // if schema topic does not exist, there is no need for its
            // watermarks

            warn!("Schemas topic does not exist");
            return Ok((HashMap::new(), TopicPartitionList::new()));
        }
    };

    let mut watermarks = HashMap::with_capacity(partitions.len());
    let mut tpl = TopicPartitionList::with_capacity(partitions.len());

    for partition in partitions {
        let partition = partition.id();

        trace!(%partition, "Fetching schemas topic partition watermarks");

        let (low_watermark, high_watermark) =
            consumer.fetch_watermarks(schema_topic, partition, fetch_timeout)?;

        // high watermark is the offset of the last consumable message in a
        // partition +1;
        // so if a high watermark is 0 it means the partition has no messages;
        // if high and low watermarks are the same it also means that the
        // partition has no messages;
        if high_watermark > 0 && high_watermark != low_watermark {
            watermarks.insert(partition, high_watermark);
        }

        tpl.add_partition_offset(schema_topic, partition, Offset::Beginning)?;
    }

    Ok((watermarks, tpl))
}

fn handle_new_schema_msg(
    msg: KafkaResult<BorrowedMessage<'_>>,
    schemas: &mut HashMap<i32, Arc<Schema>>,
) -> Result<()> {
    let msg = msg?;

    let log_span = error_span!(
        "add_new_schema_definition",
        partition = %msg.partition(),
        offset = %msg.offset()
    );

    let _span_guard = log_span.enter();

    let schema = schema_from_message(&msg)?;

    let schema_id = schema.id;

    schemas.insert(schema.id, Arc::new(schema));

    debug!(%schema_id, "Added schema definition");

    Ok(())
}

/// Calculate maximum capacity needed to load all initial schema definitions.
fn schemas_cap(watermarks: &HashMap<i32, i64>) -> usize {
    let mut cap = 0;

    for watermark in watermarks.values() {
        // just in case...
        if watermark.is_positive() {
            cap += *watermark as usize
        }
    }

    cap
}

fn schema_from_message(msg: &BorrowedMessage<'_>) -> Result<Schema> {
    let data = msg.payload().ok_or_else(|| Error::no_payload(msg))?;
    Ok(serde_json::from_slice(data)?)
}
