//! HTTP API server logic.

use std::sync::Arc;

use tokio::{sync::oneshot, task, task::JoinHandle};
use tracing::{error, info};
use warp::{Filter, Rejection};

use lib::subscription::Subscription;

use crate::config::Config;
use crate::core::Core;
use crate::error::Error;

#[derive(Debug)]
pub struct Server {
    close_server: oneshot::Sender<()>,
    server_task_handle: JoinHandle<()>,
}

const TENANT_HEADER: &str = "X-Tenant-Id";

impl Server {
    pub async fn start(config: Arc<Config>, core: Core) -> Server {
        let (close_server, close_receiver) = oneshot::channel();

        let endpoints = Server::endpoints(core);

        let (_, server) =
            warp::serve(endpoints).bind_with_graceful_shutdown(config.http.address, async {
                if let Err(e) = close_receiver.await {
                    error!("Error receiving HTTP server close signal: {}", e);
                }
            });

        info!("Started HTTP server");

        Server {
            server_task_handle: task::spawn(server),
            close_server,
        }
    }

    fn endpoints(core: Core) -> impl Filter<Extract = impl warp::Reply, Error = Rejection> + Clone {
        // endpoints to:
        // list, add, remove
        // subscriptions

        let subscriptions = warp::path("subscriptions")
            .map(move || core.clone())
            .and(warp::header::<i64>(TENANT_HEADER));

        let list = subscriptions
            .clone()
            .and(warp::get())
            .and_then(Server::list_handler);

        let add = subscriptions
            .clone()
            .and(warp::post())
            .and(warp::body::json::<Subscription>())
            .and_then(Server::add_handler);

        let remove = subscriptions
            .and(warp::path::param::<u64>())
            .and(warp::delete())
            .and_then(Server::remove_handler);

        list.or(add).or(remove).recover(Server::handle_error)
    }

    async fn list_handler(core: Core, tenant_id: i64) -> Result<impl warp::Reply, Rejection> {
        Ok(core.list(tenant_id).await?)
    }

    async fn add_handler(
        core: Core,
        tenant_id: i64,
        subscription: Subscription,
    ) -> Result<impl warp::Reply, Rejection> {
        Ok(core.add(tenant_id, &subscription).await?)
    }

    async fn remove_handler(
        core: Core,
        tenant_id: i64,
        subscription_id: u64,
    ) -> Result<impl warp::Reply, Rejection> {
        Ok(core.remove(tenant_id, subscription_id).await?)
    }

    async fn handle_error(err: Rejection) -> Result<impl warp::Reply, Rejection> {
        // TODO
        Ok("hi")
    }

    pub async fn stop(self) {
        if self.close_server.send(()).is_err() {
            error!("Could not send close signal to HTTP server. Channel receiver closed");
            return;
        }

        if let Err(e) = self.server_task_handle.await {
            error!(
                "Error waiting for HTTP server to shut down gracefully: {}",
                e
            );
        }

        info!("HTTP server stopped");
    }
}

impl warp::reject::Reject for Error {}
