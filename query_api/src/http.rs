//! HTTP API server logic.
use actix_web::error::ResponseError;
use actix_web::http::StatusCode;
use actix_web::middleware::Condition;
use actix_web::HttpResponseBuilder;
use actix_web::{dev::ServerHandle, web, App, HttpResponse, HttpServer, Responder};
use std::time::Duration;

use serde::Serialize;
use serde_json::Error as SerdeJsonError;
use tokio::{task, task::JoinHandle};
use tracing::{error, info};

use lib::validate::error::ValidationError;

use crate::olap::impls::adw::AzureDWError;
use crate::{config::Config, core::Core, error::Error};

#[derive(Debug)]
pub struct Server {
    server_handle: ServerHandle,
    server_task_handle: JoinHandle<std::io::Result<()>>,
}

struct ServerState<Olap> {
    core: Core<Olap>,
    tenant_id: i32,
}

impl Server {
    pub async fn start<Olap>(config: &Config, core: Core<Olap>) -> std::io::Result<Server>
    where
        Olap: crate::olap::Olap + Send + Sync + 'static,
    {
        let state = web::Data::new(ServerState {
            core,
            tenant_id: config.service.default_tenant_id,
        });
        let otel_metrics_enabled = config.logging.otel_metrics;
        let sentry_enabled = config.logging.sentry.enabled;

        let http_server = HttpServer::new(move || {
            App::new()
                .app_data(state.clone())
                .wrap(common::logging::actix_web::tracing_logger())
                .wrap(Condition::new(
                    otel_metrics_enabled,
                    actix_web_opentelemetry::RequestMetrics::default(),
                ))
                .wrap(Condition::new(sentry_enabled, sentry_actix::Sentry::new()))
                .service(web::scope("/query").service(
                    web::resource("/{schema_key}").route(web::post().to(Server::query::<Olap>)),
                ))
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

    async fn query<Olap>(
        state: web::Data<ServerState<Olap>>,
        schema_key: web::Path<String>,
        body: web::Bytes,
    ) -> impl Responder
    where
        Olap: crate::olap::Olap + Send + Sync + 'static,
    {
        let query = serde_json::from_slice(&body).map_err(Error::from)?;
        state
            .core
            .run_query(query, state.tenant_id, schema_key.into_inner().as_ref())
            .await
            .map(|r| {
                HttpResponseBuilder::new(StatusCode::OK)
                    .content_type("application/json")
                    .body(r.dump())
            })
    }

    pub async fn stop(self) {
        info!("Stopping web server");
        self.server_handle.stop(true).await;

        if let Err(e) = self.server_task_handle.await {
            error!("Error joining server task: {}", e);
        }

        info!("HTTP server stopped");
    }
}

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

impl ResponseError for Error {
    fn status_code(&self) -> StatusCode {
        match self {
            Error::ValidationList(_) => StatusCode::BAD_REQUEST,
            Error::Validation(ValidationError::SchemaNotFound { .. })
            | Error::Validation(ValidationError::SchemaNotConfigured { .. }) => {
                StatusCode::NOT_FOUND
            }
            Error::Validation(_) => StatusCode::BAD_REQUEST,
            // serde is used to deserialize user queries
            Error::SerdeJSON(_) => StatusCode::BAD_REQUEST,
            Error::AzureDWError(err) => match err {
                AzureDWError::ServerUnavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            },
            Error::SparkError(_) => StatusCode::INTERNAL_SERVER_ERROR,

            Error::Config(_)
            | Error::Logging(_)
            | Error::IO(_)
            | Error::Kafka(_)
            | Error::Json(_)
            | Error::Schema(_)
            | Error::ClickhouseHttp { .. }
            | Error::Reqwest(_)
            | Error::BadClickhouseHttpQuery { .. }
            | Error::NoExtendedMainQuery => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn error_response(&self) -> HttpResponse {
        let status_code = self.status_code();
        let mut res = HttpResponse::build(status_code);

        match self {
            Error::ValidationList(errs) => res.json(&ApiErrors::validation_list(errs)),
            Error::Validation(err) => res.json(&ApiErrors::validation(err)),
            // serde is used to deserialize user queries
            Error::SerdeJSON(err) => res.json(&ApiErrors::from(err)),
            Error::AzureDWError(err) => {
                error!("Encountered Azure DW error: {}", err);
                match err {
                    AzureDWError::ServerUnavailable(_) => res.json(&ApiErrors::unavailable()),
                    _ => res.json(&ApiErrors::internal()),
                }
            }
            Error::SparkError(err) => {
                error!("Encountered Spark error: {:?}", err);
                res.json(&ApiErrors::internal())
            }

            err @ (Error::Config(_)
            | Error::Logging(_)
            | Error::IO(_)
            | Error::Kafka(_)
            | Error::Json(_)
            | Error::Schema(_)
            | Error::ClickhouseHttp { .. }
            | Error::Reqwest(_)
            | Error::BadClickhouseHttpQuery { .. }
            | Error::NoExtendedMainQuery) => {
                error!("Encountered internal error: {}", err);
                res.json(&ApiErrors::internal())
            }
        }
    }
}
