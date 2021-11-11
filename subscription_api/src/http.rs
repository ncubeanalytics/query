//! HTTP API server logic.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use tokio::{sync::oneshot, task, task::JoinHandle};
use tracing::{debug, error, info};
use url::form_urlencoded;
use warp::http::HeaderMap;
use warp::{filters::body::BodyDeserializeError as DeserializeError, Filter, Rejection};

use lib::subscription::Subscription;
use lib::validate::error::ValidationError as LibValidationError;

use crate::config::{HTTPConfig, SubscriptionsConfig};
use crate::core::Core;
use crate::error::Error;
use crate::storage::error::StorageError;
use crate::validate::error::ValidationError;

#[derive(Debug)]
pub struct Server {
    close_server: oneshot::Sender<()>,
    server_task_handle: JoinHandle<()>,
}

const TENANT_HEADER: &str = "X-Tenant-Id";

#[derive(Debug, Deserialize, Serialize)]
struct ListQueryParams {
    delivery_type: Option<String>,
    #[serde(deserialize_with = "deserialize_query")]
    query: Option<String>,
}

fn deserialize_query<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let encoded: Option<String> = Option::deserialize(deserializer)?;
    if let Some(enc) = encoded {
        let decoded: String = form_urlencoded::parse(enc.as_bytes())
            .map(|(key, val)| [key, val].concat())
            .collect();
        Ok(Some(decoded))
    } else {
        Ok(None)
    }
}

impl Server {
    pub async fn start(
        http_config: &HTTPConfig,
        subscriptions_config: &SubscriptionsConfig,
        core: Core,
    ) -> Server {
        let (close_server, close_receiver) = oneshot::channel();

        let endpoints = Server::endpoints(core, subscriptions_config.default_tenant_id);

        debug!(address = %http_config.address, "Starting HTTP server");

        let (_, server) =
            warp::serve(endpoints).bind_with_graceful_shutdown(http_config.address, async {
                if let Err(e) = close_receiver.await {
                    error!("Error receiving HTTP server close signal: {}", e);
                }
            });

        Server {
            server_task_handle: task::spawn(server),
            close_server,
        }
    }

    fn endpoints(
        core: Core,
        default_tenant_id: Option<i32>,
    ) -> impl Filter<Extract = impl warp::Reply, Error = Rejection> + Clone {
        // endpoints to:
        // list, add, remove
        // subscriptions

        let mut headers = HeaderMap::new();
        headers.insert("Content-Type", "application/json".parse().unwrap());

        let default_tenant_id_clone = default_tenant_id.clone();
        let header_or_default = if let Some(default_tenant_id_clone) = default_tenant_id_clone {
            warp::header::optional::<i32>(TENANT_HEADER)
                .map(move |v: Option<i32>| v.unwrap_or(default_tenant_id_clone))
                .boxed()
        } else {
            warp::header::<i32>(TENANT_HEADER).boxed()
        };

        let subscriptions = warp::path("subscriptions")
            .map(move || core.clone())
            .and(header_or_default);

        let list = subscriptions
            .clone()
            .and(warp::get())
            .and(warp::query::<ListQueryParams>())
            .and_then(Server::list_handler);

        let add = subscriptions
            .clone()
            .and(warp::post())
            .and(warp::body::json::<Subscription>())
            .and_then(Server::add_handler);

        let remove = subscriptions
            .and(warp::path::param::<i32>())
            .and(warp::delete())
            .and_then(Server::remove_handler);

        list.or(add)
            .or(remove)
            .recover(Server::handle_error)
            .with(warp::reply::with::headers(headers))
    }

    async fn list_handler(
        core: Core,
        tenant_id: i32,
        query_params: ListQueryParams,
    ) -> Result<impl warp::Reply, Rejection> {
        Ok(core
            .list(
                tenant_id,
                query_params.delivery_type.as_deref(),
                query_params.query.as_deref(),
            )
            .await?)
    }

    async fn add_handler(
        core: Core,
        tenant_id: i32,
        subscription: Subscription,
    ) -> Result<impl warp::Reply, Rejection> {
        Ok(core.add(tenant_id, &subscription).await?)
    }

    async fn remove_handler(
        core: Core,
        tenant_id: i32,
        subscription_id: i32,
    ) -> Result<impl warp::Reply, Rejection> {
        Ok(core.remove(tenant_id, subscription_id).await?)
    }

    async fn handle_error(
        err: Rejection,
    ) -> Result<warp::reply::WithStatus<warp::reply::Json>, Rejection> {
        if let Some(err) = err.find::<Error>() {
            let (status_code, body) = match err {
                Error::Validation(
                    err @ ValidationError::Lib(LibValidationError::SchemaNotFound { .. }),
                ) => (
                    warp::http::StatusCode::NOT_FOUND,
                    warp::reply::json(&ApiErrors::validation(err)),
                ),
                Error::Validation(err) => (
                    warp::http::StatusCode::BAD_REQUEST,
                    warp::reply::json(&ApiErrors::validation(err)),
                ),
                Error::ValidationList(errs) => (
                    warp::http::StatusCode::BAD_REQUEST,
                    warp::reply::json(&ApiErrors::validation_list(errs)),
                ),
                Error::Storage(e @ StorageError::SubscriptionNotFound { .. }) => (
                    warp::http::StatusCode::NOT_FOUND,
                    warp::reply::json(&ApiErrors::service(e)),
                ),
                Error::Config(_)
                | Error::Logging(_)
                | Error::IO(_)
                | Error::Schema(_)
                | Error::Storage(_) => {
                    error!(%err, "Encountered internal error");

                    (
                        warp::http::StatusCode::INTERNAL_SERVER_ERROR,
                        warp::reply::json(&ApiErrors::internal()),
                    )
                }
            };

            return Ok(warp::reply::with_status(body, status_code));
        }

        // return JSON on parsing errors
        if let Some(err) = err.find::<DeserializeError>() {
            return Ok(warp::reply::with_status(
                warp::reply::json(&ApiErrors::from(err)),
                warp::http::StatusCode::BAD_REQUEST,
            ));
        }

        Err(err)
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

// ERROR HANDLING TYPES

impl warp::reject::Reject for Error {}

#[derive(Debug, Serialize)]
struct ApiErrors<E> {
    errors: Vec<E>,
}

impl<'e, E> ApiErrors<ApiServiceError<'e, E>>
where
    E: std::error::Error,
{
    fn service(e: &E) -> ApiErrors<ApiServiceError<E>> {
        ApiErrors {
            errors: vec![ApiServiceError::new(e)],
        }
    }
}

impl<'v> ApiErrors<ApiValidationError<'v>> {
    fn validation(error: &ValidationError) -> ApiErrors<ApiValidationError> {
        ApiErrors {
            errors: vec![error.into()],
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
}

impl From<&DeserializeError> for ApiErrors<ApiError> {
    fn from(e: &DeserializeError) -> ApiErrors<ApiError> {
        ApiErrors {
            errors: vec![ApiError::from(e)],
        }
    }
}

#[derive(Debug, Serialize)]
struct ApiError {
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
}

impl From<&DeserializeError> for ApiError {
    fn from(e: &DeserializeError) -> ApiError {
        ApiError {
            error: "parse_json",
            description: e.to_string(),
        }
    }
}

/// Wrap a validation error to make it human friendly.
/// `description` will be the display string of the error.
/// When serializing, non-lib errors will be skipped.
#[derive(Debug, Serialize)]
struct ApiValidationError<'v> {
    description: String,
    #[serde(flatten, serialize_with = "serialize_validation_error")]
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

/// Custom validation error serialization to remove the extra "Lib" layer.
fn serialize_validation_error<S>(err: &ValidationError, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    use ValidationError::*;

    match err {
        Lib(e) => e.serialize(serializer),
        MetricsPresent | DrilldownPresent | SourcePresent | SortPresent | ColumnsPresent
        | LimitPresent | TotalsPresent => err.serialize(serializer),
    }
}

/// Similarly to ApiValidationError, wraps other errors coming from the service
/// to make them human friendly.
#[derive(Debug, Serialize)]
struct ApiServiceError<'e, E> {
    description: String,
    #[serde(flatten)]
    err: &'e E,
}

impl<'e, E> ApiServiceError<'e, E>
where
    E: std::error::Error,
{
    fn new(err: &'e E) -> ApiServiceError<E> {
        ApiServiceError {
            description: err.to_string(),
            err,
        }
    }
}
