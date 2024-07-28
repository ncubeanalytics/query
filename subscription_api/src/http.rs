//! HTTP API server logic.
use actix_web::error::{JsonPayloadError, ResponseError};
use actix_web::http::StatusCode;
use actix_web::middleware::Condition;
use actix_web::HttpResponseBuilder;
use actix_web::{dev::ServerHandle, web, App, HttpResponse, HttpServer, Responder};
use serde::{Deserialize, Serialize, Serializer};
use std::fmt::{Debug, Display, Formatter};
use std::time::Duration;
use tokio::{task, task::JoinHandle};
use tracing::{error, info};

use lib::subscription::Subscription;
use lib::validate::error::ValidationError as LibValidationError;

use crate::config::Config;
use crate::core::Core;
use crate::error::{Error, Result};
use crate::storage::error::StorageError;
use crate::validate::error::ValidationError;

#[derive(Debug)]
pub struct Server {
    server_handle: ServerHandle,
    server_task_handle: JoinHandle<std::io::Result<()>>,
}

#[derive(Debug, Deserialize, Serialize)]
struct ListQueryParams {
    schema_key: Option<String>,
    delivery_type: Option<String>,
    query: Option<String>,
}

struct ServerState {
    core: Core,
    tenant_id: i32,
}

impl Server {
    pub async fn start(config: &Config, core: Core) -> Result<Server> {
        let state = web::Data::new(ServerState {
            core,
            tenant_id: config.service.default_tenant_id,
        });
        let otel_metrics_enabled = config.logging.otel_metrics;
        let sentry_enabled = config.logging.sentry.enabled;

        let http_server = HttpServer::new(move || {
            let json_cfg =
                web::JsonConfig::default().error_handler(|err, _req| JsonInputError(err).into());

            App::new()
                .app_data(json_cfg)
                .app_data(state.clone())
                .wrap(common::logging::actix_web::tracing_logger())
                .wrap(Condition::new(
                    otel_metrics_enabled,
                    actix_web_opentelemetry::RequestMetrics::default(),
                ))
                .wrap(Condition::new(sentry_enabled, sentry_actix::Sentry::new()))
                .service(
                    web::scope("/subscription")
                        .service(
                            web::resource("")
                                .route(web::get().to(Server::list))
                                .route(web::post().to(Server::create)),
                        )
                        .service(web::resource("/{id}").route(web::delete().to(Server::remove))),
                )
                .default_service(web::route().to(|| HttpResponse::NotFound()))
        })
        .disable_signals()
        .keep_alive(Duration::from_secs(config.service.keepalive_seconds))
        .workers(config.service.num_workers)
        .bind(&config.service.address)?;

        // in case we bind to any available port
        let bound_addrs = http_server.addrs();
        info!("Server listening at {:?}", bound_addrs);
        let server = http_server.run();
        let server_handle = server.handle();

        Ok(Server {
            server_task_handle: task::spawn(server),
            server_handle,
        })
    }

    async fn list(
        state: web::Data<ServerState>,
        query_params: web::Query<ListQueryParams>,
    ) -> impl Responder {
        state
            .core
            .list(
                state.tenant_id,
                query_params.schema_key.as_deref(),
                query_params.delivery_type.as_deref(),
                query_params.query.as_deref(),
            )
            .await
            .map(|r| json_res_builder(StatusCode::OK).body(r))
    }

    async fn create(
        state: web::Data<ServerState>,
        subscription: web::Json<Subscription>,
    ) -> impl Responder {
        state
            .core
            .add(state.tenant_id, &subscription)
            .await
            .map(|r| json_res_builder(StatusCode::CREATED).body(r))
    }

    async fn remove(
        state: web::Data<ServerState>,
        subscription_id: web::Path<i32>,
    ) -> impl Responder {
        state
            .core
            .remove(state.tenant_id, subscription_id.into_inner())
            .await
            .map(|r| json_res_builder(StatusCode::OK).body(r))
    }

    pub async fn stop(self) {
        info!("Stopping web server");
        // true means gracefully
        self.server_handle.stop(true).await;

        if let Err(err) = self.server_task_handle.await {
            error!(%err, "Error joining server task");
        }

        info!("HTTP server stopped");
    }
}

#[derive(Debug)]
struct JsonInputError(JsonPayloadError);

impl Display for JsonInputError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl ResponseError for JsonInputError {
    fn error_response(&self) -> HttpResponse {
        let status_code = self.0.status_code();
        let mut res = HttpResponse::build(status_code);
        res.json(ApiErrors {
            errors: vec![ApiError {
                error: "parse_json",
                description: self.0.to_string(),
            }],
        })
    }
}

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
fn serialize_validation_error<S>(
    err: &ValidationError,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error>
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

fn json_res_builder(status_code: StatusCode) -> HttpResponseBuilder {
    let mut builder = HttpResponseBuilder::new(status_code);
    builder.content_type("application/json");
    builder
}

impl ResponseError for Error {
    fn status_code(&self) -> StatusCode {
        match self {
            Error::Validation(ValidationError::Lib(LibValidationError::SchemaNotFound {
                ..
            }))
            | Error::Validation(ValidationError::Lib(LibValidationError::SchemaNotConfigured {
                ..
            })) => StatusCode::NOT_FOUND,
            Error::Validation(_) => StatusCode::BAD_REQUEST,
            Error::ValidationList(_) => StatusCode::BAD_REQUEST,
            Error::Storage(StorageError::SubscriptionNotFound { .. }) => StatusCode::NOT_FOUND,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn error_response(&self) -> HttpResponse {
        let status_code = self.status_code();
        let mut res = HttpResponse::build(status_code);

        match self {
            Error::Validation(err) => res.json(&ApiErrors::validation(err)),
            Error::ValidationList(errs) => res.json(&ApiErrors::validation_list(errs)),
            Error::Storage(e @ StorageError::SubscriptionNotFound { .. }) => {
                res.json(&ApiErrors::service(e))
            }
            _ => {
                error!(
                    "Sending {} response to client. Internal error: {}",
                    status_code, self
                );
                res.json(ApiErrors::internal())
            }
        }
    }
}
