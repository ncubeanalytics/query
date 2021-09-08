//! Schema definition related logic, task and structs.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use futures::StreamExt;
use rdkafka::{
    consumer::{Consumer, StreamConsumer},
    error::KafkaResult,
    message::{BorrowedMessage, Message},
    topic_partition_list::{Offset, TopicPartitionList},
    ClientConfig,
};
use serde::{Deserialize, Serialize};
use tokio::{
    select,
    sync::{mpsc, oneshot},
    task::{self, JoinHandle},
};
use tracing::{debug, error, error_span, info, trace, warn};

use crate::config::{KafkaConfig, SchemasKafkaConfig};
use crate::error::{Error, Result};

const CHAN_CAP: usize = 512;

/// Schema data, in the format sent by schema_push.
#[derive(Debug, Deserialize)]
struct SchemaRaw {
    id: i64,
    tenant_id: i64,
    revisions: Vec<Revision>,
}

/// Schema data, using a HashMap to store revisions for faster access.
#[derive(Debug, Deserialize)]
#[serde(from = "SchemaRaw")]
pub struct Schema {
    pub(crate) id: i64,
    pub(crate) tenant_id: i64,
    pub(crate) revisions: HashMap<u32, Revision>,
    pub(crate) latest_revision: u32,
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
    pub(crate) revision: u32,
    pub(crate) fields: HashMap<String, Field>,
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
    pub(crate) name: String,
    pub(crate) data_type: DataType,
    pub(crate) required: bool,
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

pub struct SchemaTrackerConfig {
    kafka: KafkaConfig,
    schemas_kafka: SchemasKafkaConfig,
}

impl From<(KafkaConfig, SchemasKafkaConfig)> for SchemaTrackerConfig {
    fn from((kafka, schemas_kafka): (KafkaConfig, SchemasKafkaConfig)) -> SchemaTrackerConfig {
        SchemaTrackerConfig {
            kafka,
            schemas_kafka,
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
    pub async fn start(
        kafka: KafkaConfig,
        schemas_kafka: SchemasKafkaConfig,
    ) -> Result<SchemaTracker> {
        // create kafka schema definition consumer
        let mut consumer_config = ClientConfig::new();

        consumer_config.set("bootstrap.servers", &kafka.servers);
        consumer_config.set("group.id", &schemas_kafka.group_id);

        consumer_config.set("enable.auto.commit", "false");

        // avoid the "connect to ipv6 failed" error
        consumer_config.set("broker.address.family", "v4");

        let consumer = consumer_config.create()?;

        let (task_cmds, cmds_rx) = mpsc::channel(CHAN_CAP);
        let (startup_status_tx, startup_status_rx) = oneshot::channel();

        // start task
        let handle = task::spawn(schema_tracker_task(
            SchemaTrackerConfig::from((kafka, schemas_kafka)),
            consumer,
            cmds_rx,
            startup_status_tx,
        ));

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
            .map_err(|_| Error::SchemasTaskClosed)?;

        if let Err(err) = self.handle.await {
            error!(%err, "Error joining schema tracking task");
        }

        info!("Schema tracking task stopped");

        Ok(())
    }

    pub async fn get(&self, schema_id: i64) -> Result<Option<Arc<Schema>>> {
        let (response, recv_response) = oneshot::channel();

        self.task_cmds
            .send(TaskCmd::Get {
                schema_id,
                response,
            })
            .await
            .map_err(|_| Error::SchemasTaskClosed)?;

        recv_response.await.map_err(|_| {
            // means that the task is somehow closed
            Error::SchemasTaskClosed
        })
    }
}

enum TaskCmd {
    Stop,
    Get {
        schema_id: i64,
        response: oneshot::Sender<Option<Arc<Schema>>>,
    },
}

/// The task will first load all available schema definitions from Kafka.
/// Once all schemas are loaded a signal will be sent through the oneshot
/// startup status channel.
async fn schema_tracker_task(
    config: SchemaTrackerConfig,
    consumer: StreamConsumer,
    mut cmds_rx: mpsc::Receiver<TaskCmd>,
    startup_status_tx: oneshot::Sender<Result<()>>,
) {
    let log_span = error_span!("schema_tracker_task");
    let _span_guard = log_span.enter();

    info!("Starting schema definition tracker");

    // HashMap that will hold all schema definitions.
    let mut schemas = HashMap::new();

    debug!("Loading all available schema definitions");

    // get high watermarks for schema topic to know how many schema definitions
    // we need to consume
    let (mut watermarks, assign_tpl) = match get_schemas_partitions(&consumer, &config) {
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
    config: &SchemaTrackerConfig,
) -> Result<(HashMap<i32, i64>, TopicPartitionList)> {
    let log_span =
        error_span!("get_schemas_watermarks", schemas_topic = %config.schemas_kafka.topic);
    let _span_guard = log_span.enter();

    debug!("Fetching watermarks for schema topic");

    let metadata =
        consumer.fetch_metadata(Some(&config.schemas_kafka.topic), config.kafka.timeout)?;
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

        let (low_watermark, high_watermark) = consumer.fetch_watermarks(
            &config.schemas_kafka.topic,
            partition,
            config.kafka.timeout,
        )?;

        // high watermark is the offset of the last consumable message in a
        // partition +1;
        // so if a high watermark is 0 it means the partition has no messages;
        // if high and low watermarks are the same it also means that the
        // partition has no messages;
        if high_watermark > 0 && high_watermark != low_watermark {
            watermarks.insert(partition, high_watermark);
        }

        tpl.add_partition_offset(&config.schemas_kafka.topic, partition, Offset::Beginning)?;
    }

    Ok((watermarks, tpl))
}

fn handle_new_schema_msg(
    msg: KafkaResult<BorrowedMessage<'_>>,
    schemas: &mut HashMap<i64, Arc<Schema>>,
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
