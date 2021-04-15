//! HTTP API server logic.

use std::sync::Arc;

use hyper::Body;
use tokio::{sync::oneshot, task, task::JoinHandle};
use tracing::{error, info};
use warp::{reply::Response, Filter};

use crate::config::Config;
use crate::core::Core;
use crate::error::Error;
use crate::parse::Query;

#[derive(Debug)]
pub struct Server {
    close_server: oneshot::Sender<()>,
    server_task_handle: JoinHandle<()>,
}

impl Server {
    pub async fn start(config: Arc<Config>, core: Core) -> Server {
        let query_filter = warp::post()
            .map(move || core.clone())
            .and(warp::path!("query" / i64))
            .and(warp::body::json())
            .and_then(Server::query_handler);

        let (close_server, close_receiver) = oneshot::channel();

        let (_, server) =
            warp::serve(query_filter).bind_with_graceful_shutdown(config.http.address, async {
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

    async fn query_handler(
        core: Core,
        schema_id: i64,
        query: Query,
    ) -> Result<impl warp::Reply, warp::Rejection> {
        core.run_query(query, schema_id)
            .await
            .map(|res| Response::new(Body::wrap_stream(res)))
            .map_err(warp::reject::custom)
    }

    pub async fn stop(self) {
        if let Err(_) = self.close_server.send(()) {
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

// TODO: Handle errors (rejections) properly
