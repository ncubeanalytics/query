//! SubscriptionTracker:
//! * polls the storage layers for changes in subscriptions (added/removed) at configurable
//!   intervals
//! * caches subscription progress and persists to storage at configurable intervals

use std::pin::Pin;

use tokio::{
    select,
    sync::mpsc,
    task::{self, JoinHandle},
    time::{sleep, Duration, Sleep},
};
use tracing::{debug, error, error_span, trace};
use tracing_futures::Instrument;

use lib::query::Query;
use lib::subscription::{Delivery, Subscription as LibSubscription};

use crate::config::SubscriptionsConfig;

pub mod storage;

use storage::SubscriptionStorage;

const CMD_CHAN_CAP: usize = 128;
const CHANGES_CHAN_CAP: usize = 512;
const PROGRESS_CACHE_CAP: usize = 256;

pub struct SubscriptionTracker {
    cmds: mpsc::Sender<Cmd>,
    task_handle: JoinHandle<()>,
}

/// Wrapper around query_lib Subscription containing some additional data needed to handle it.
#[derive(Debug)]
pub struct Subscription {
    subscription_id: i32,
    lib_subscription: LibSubscription,
}

impl Subscription {
    pub fn query(&self) -> &Query {
        &self.lib_subscription.query
    }

    pub fn delivery(&self) -> &Delivery {
        &self.lib_subscription.delivery
    }
}

#[derive(Debug)]
pub enum SubscriptionChange {
    Added(Subscription),
    Removed(Subscription),
}

#[derive(Debug)]
struct SubscriptionProgress {
    subscription_id: i32,
    partition: i32,
    offset: i64,
}

impl SubscriptionTracker {
    /// Returns the SubscriptionTracker and the mpsc::Receiver for subscription changes.
    pub fn start(
        config: SubscriptionsConfig,
        storage: SubscriptionStorage,
    ) -> (SubscriptionTracker, mpsc::Receiver<SubscriptionChange>) {
        let (cmds, cmds_rx) = mpsc::channel(CMD_CHAN_CAP);
        let (changes_tx, changes_rx) = mpsc::channel(CHANGES_CHAN_CAP);

        // start the task
        (
            SubscriptionTracker {
                cmds,
                task_handle: task::spawn(
                    tracker_task(config, storage, cmds_rx, changes_tx)
                        .instrument(error_span!("subscription_tracker_task")),
                ),
            },
            changes_rx,
        )
    }

    /// Cache subscription progress to save to storage at the configured time interval.
    pub async fn cache_progress(&self, subscription_id: i32, partition: i32, offset: i64) {
        if self
            .cmds
            .send(Cmd::Progress(SubscriptionProgress {
                subscription_id,
                partition,
                offset,
            }))
            .await
            .is_err()
        {
            error!("Tried to send a subscription progress command to a closed receiver");
        }
    }

    pub async fn stop(self) {
        if self.cmds.send(Cmd::Stop).await.is_err() {
            error!("Tried to send subscription tracker stop command to a closed receiver");
        }
    }
}

/// Commands sent to the tracker task.
enum Cmd {
    Progress(SubscriptionProgress),
    Stop,
}

async fn tracker_task(
    config: SubscriptionsConfig,
    mut storage: SubscriptionStorage,
    mut cmds: mpsc::Receiver<Cmd>,
    changes_tx: mpsc::Sender<SubscriptionChange>,
) {
    debug!("Starting subscription tracker task");

    let mut poll_timer = new_pinned_timer(config.poll_interval);
    let mut save_progress_timer = new_pinned_timer(config.save_progress_interval);
    let mut progress_cache = Vec::with_capacity(PROGRESS_CACHE_CAP);

    loop {
        select! {
            // CHANGE POLL INTERVAL
            _ = &mut poll_timer => {
                debug!("Polling for subscription updates");

                // get all subscription changes from storage and forward them to changes_tx
                match storage.get_latest_changes().await {
                    Ok(changes) => {
                        for change in changes.into_iter() {
                            if changes_tx.send(change).await.is_err() {
                                error!("Tried to send a subscription change to a closed receiver");
                            }
                        }
                    }

                    Err(err) => {
                        error!(%err, "Error fetching subscription changes from storage");
                    }
                }

                // reset the timer
                poll_timer = new_pinned_timer(config.poll_interval);
            }

            // SAVE PROGRESS INTERVAL
            _ = &mut save_progress_timer => {
                // only call storage method if there is any progress to save
                if !progress_cache.is_empty() {
                    debug!("Committing subscription progress to storage");

                    if let Err(err) = storage.set_progress(&progress_cache).await {
                        error!(%err, "Error saving subscription progress list to storage");
                    } else {
                        // reset the cache if save was successful
                        progress_cache = Vec::with_capacity(PROGRESS_CACHE_CAP);
                    }
                }

                // reset the timer
                save_progress_timer = new_pinned_timer(config.save_progress_interval);
            }

            // COMMANDS
            cmd = cmds.recv() => {
                match cmd {
                    Some(Cmd::Progress(progress)) => {
                        trace!(?progress, "Received subscription progress to cache");

                        progress_cache.push(progress);
                    }

                    Some(Cmd::Stop) => {
                        debug!("Received stop command. Stopping.");

                        return;
                    }

                    None => {
                        error!("Received None on command channel");
                    }
                }
            }
        }
    }
}

fn new_pinned_timer(interval: u64) -> Pin<Box<Sleep>> {
    Box::pin(sleep(Duration::from_millis(interval)))
}
