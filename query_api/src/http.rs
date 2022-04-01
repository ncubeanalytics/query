//! HTTP API server logic.

use std::sync::Arc;

use bytes::Bytes;
use serde::Serialize;
use serde_json::Error as SerdeJsonError;
use tokio::{sync::oneshot, task, task::JoinHandle};
use tracing::{debug, error, info};
use warp::{
    http::{HeaderMap, StatusCode},
    reply::{self, Json, WithStatus},
    Filter, Rejection,
};

use lib::validate::error::ValidationError;

use crate::olap::impls::adw::AzureDWError;
use crate::{config::Config, core::Core, error::Error, olap::Olap};

const TENANT_HEADER: &str = "X-Tenant-Id";

#[derive(Debug)]
pub struct Server {
    close_server: oneshot::Sender<()>,
    server_task_handle: JoinHandle<()>,
}

impl Server {
    pub async fn start<O>(config: &Config, core: Arc<Core<O>>) -> Server
    where
        O: Olap + Send + Sync + 'static,
    {
        let mut headers = HeaderMap::with_capacity(1);
        headers.insert("Content-Type", "application/json".parse().unwrap());

        let default_tenant_id_clone = config.service.default_tenant_id;
        let header_or_default = if let Some(default_tenant_id_clone) = default_tenant_id_clone {
            warp::header::optional::<i32>(TENANT_HEADER)
                .map(move |v: Option<i32>| v.unwrap_or(default_tenant_id_clone))
                .boxed()
        } else {
            warp::header::<i32>(TENANT_HEADER).boxed()
        };

        let query_filter = warp::post()
            .map(move || core.clone())
            .and(header_or_default)
            .and(warp::path!("query" / i32))
            // parse json in query_handler for easier error handling
            .and(warp::body::bytes())
            .and_then(Server::query_handler)
            .recover(handle_error)
            .with(warp::reply::with::headers(headers));

        let (close_server, close_receiver) = oneshot::channel();

        debug!(address = %config.service.http_address, "Starting HTTP server");

        let (_, server) = warp::serve(query_filter).bind_with_graceful_shutdown(
            config.service.http_address,
            async {
                if let Err(e) = close_receiver.await {
                    error!("Error receiving HTTP server close signal: {}", e);
                }
            },
        );

        info!("Started HTTP server");

        Server {
            server_task_handle: task::spawn(server),
            close_server,
        }
    }

    async fn query_handler<O>(
        core: Arc<Core<O>>,
        tenant_id: i32,
        schema_id: i32,
        body: Bytes,
    ) -> Result<impl warp::Reply, Rejection>
    where
        O: Olap,
    {
        let query = serde_json::from_slice(&body).map_err(Error::from)?;
        Ok(core
            .run_query(query, tenant_id, schema_id)
            .await
            .map(|res| res.dump())?)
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

// ERROR HANDLING

impl warp::reject::Reject for Error {}

#[derive(Debug, Serialize)]
struct ApiErrors<E> {
    errors: Vec<E>,
}

impl<'v> ApiErrors<ApiValidationError<'v>> {
    fn validation(error: &ValidationError) -> ApiErrors<ApiValidationError> {
        ApiErrors {
            errors: vec![ApiValidationError::from(error)],
        }
    }

    fn validation_list(errors: &[ValidationError]) -> ApiErrors<ApiValidationError> {
        ApiErrors {
            errors: errors.iter().map(ApiValidationError::from).collect(),
        }
    }
}

impl ApiErrors<ApiError> {
    fn internal() -> ApiErrors<ApiError> {
        ApiErrors {
            errors: vec![ApiError::internal()],
        }
    }

    fn unavailable() -> ApiErrors<ApiError> {
        ApiErrors {
            errors: vec![ApiError::unavailable()],
        }
    }
}

impl<E> From<E> for ApiErrors<ApiError>
where
    E: Into<ApiError>,
{
    fn from(err: E) -> ApiErrors<ApiError> {
        ApiErrors {
            errors: vec![err.into()],
        }
    }
}

/// Wrap a validation error to make it human friendly.
/// `description` is the (human friendly) display string of the error.
#[derive(Debug, Serialize)]
struct ApiValidationError<'v> {
    description: String,
    #[serde(flatten)]
    err: &'v ValidationError,
}

impl<'v> From<&'v ValidationError> for ApiValidationError<'v> {
    fn from(err: &'v ValidationError) -> ApiValidationError<'v> {
        ApiValidationError {
            description: err.to_string(),
            err,
        }
    }
}

/// Other errors.
#[derive(Debug, Serialize)]
struct ApiError {
    /// The error code.
    error: &'static str,
    description: String,
}

impl ApiError {
    fn internal() -> ApiError {
        ApiError {
            error: "internal_server_error",
            description: "Internal server error".to_string(),
        }
    }
    fn unavailable() -> ApiError {
        ApiError {
            error: "service_unavailable",
            description: "Service unavailable".to_string(),
        }
    }
}

impl From<&SerdeJsonError> for ApiError {
    fn from(err: &SerdeJsonError) -> ApiError {
        ApiError {
            error: "parse_query_json",
            description: err.to_string(),
        }
    }
}

/// Return proper status codes and error contents.
async fn handle_error(err: Rejection) -> Result<WithStatus<Json>, Rejection> {
    use ValidationError::*;

    if let Some(err) = err.find::<Error>() {
        let (status_code, body) = match err {
            Error::ValidationList(errs) => (
                StatusCode::BAD_REQUEST,
                reply::json(&ApiErrors::validation_list(errs)),
            ),
            Error::Validation(err @ SchemaNotFound { .. })
            | Error::Validation(err @ SchemaNotConfigured { .. }) => (
                StatusCode::NOT_FOUND,
                reply::json(&ApiErrors::validation(err)),
            ),
            Error::Validation(err) => (
                StatusCode::BAD_REQUEST,
                reply::json(&ApiErrors::validation(err)),
            ),
            // serde is used to deserialize user queries
            Error::SerdeJSON(err) => (StatusCode::BAD_REQUEST, reply::json(&ApiErrors::from(err))),
            Error::AzureDWError(err) => {
                error!(%err, "Encountered Azure DW error");
                match err {
                    AzureDWError::ServerUnavailable(_) => (
                        StatusCode::SERVICE_UNAVAILABLE,
                        reply::json(&ApiErrors::unavailable()),
                    ),
                    _ => (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        reply::json(&ApiErrors::internal()),
                    ),
                }
            }

            Error::Config(_)
            | Error::Logging(_)
            | Error::IO(_)
            | Error::Kafka(_)
            | Error::Json(_)
            | Error::Schema(_)
            | Error::ClickhouseHttp { .. }
            | Error::Reqwest(_)
            | Error::BadClickhouseHttpQuery { .. }
            | Error::NoExtendedMainQuery => {
                error!(%err, "Encountered internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    reply::json(&ApiErrors::internal()),
                )
            }
        };

        return Ok(reply::with_status(body, status_code));
    }

    // just leave other errors as they are
    Err(err)
}
