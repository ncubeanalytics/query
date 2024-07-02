//! OLAP interface implementation for Clickhouse.

use std::convert::TryFrom;

use async_trait::async_trait;
use json::JsonValue;
use reqwest::{
    header::{HeaderMap, HeaderValue},
    Client as HTTPClient,
};
use tracing::error;
use url::Url;

use lib::query::Query;
use lib::validate::ExtendedQueries;

use crate::error::{Error, Result};
use crate::{config::ClickhouseConfig, olap::Olap};

mod util;

use util::*;

#[derive(Debug)]
pub struct Clickhouse {
    http: HTTPClient,
    url: Url,
}

#[async_trait]
impl Olap for Clickhouse {
    async fn run(&self, extended_queries: &ExtendedQueries, table: &str) -> Result<JsonValue> {
        let ch_query = ClickhouseQuery::build(extended_queries, table);

        let result = self.send_query(ch_query).await?;

        process_result(
            // main query is the last in extended list
            &extended_queries
                .queries
                .last()
                .ok_or(Error::NoExtendedMainQuery)?
                .query,
            result,
        )
    }
}

impl Clickhouse {
    pub fn new(config: &ClickhouseConfig) -> Result<Clickhouse> {
        // url will be built manually. using parse just to create it
        let mut url = Url::parse("http://a").expect("impossible");

        url.set_host(Some(&config.host))
            .map_err(|_| Error::ch_http("could not set url host"))?;

        url.set_port(Some(config.port))
            .map_err(|_| Error::ch_http("could not set url port"))?;

        if let Some(u) = &config.user {
            url.set_username(u)
                .map_err(|_| Error::ch_http("could not set url user"))?;
        }

        if let Some(password_path) = &config.password_path {
            let password = std::fs::read_to_string(password_path)?;
            url.set_password(Some(password.as_str()))
                .map_err(|_| Error::ch_http("could not set url password"))?;
        }

        // put the configured database in the headers
        let mut headers = HeaderMap::with_capacity(1);
        let db_header_value = HeaderValue::try_from(&config.database)
            .map_err(|_| Error::ch_http("could not set database header"))?;
        headers.insert("X-ClickHouse-Database", db_header_value);

        let http = HTTPClient::builder().default_headers(headers).build()?;

        Ok(Clickhouse { http, url })
    }

    async fn send_query(&self, query: ClickhouseQuery) -> Result<JsonValue> {
        let res = self
            .http
            .post(self.url.clone())
            .query(&query.params)
            .body(query.sql)
            .send()
            .await?;

        let status = res.status();

        let body_text = res.text().await?;

        if status.is_client_error() || status.is_server_error() {
            error!(
                %status,
                %body_text,
                "Error received from Clickhouse after query request"
            );

            return Err(Error::bad_clickhouse_query(status, body_text));
        }

        Ok(json::parse(&body_text)?)
    }
}

/// Process the Clickhouse query result. Extract the relevant and remove the
/// irrelevant parts.
fn process_result(main_query: &Query, mut result: JsonValue) -> Result<JsonValue> {
    // 1 for data, 1 for totals
    let mut processed = json::object::Object::with_capacity(3);

    let data = result["data"].take();

    processed.insert("row_count", data.len().into());
    processed.insert("rows", data);

    // XXX: if no data, this returns an empty object. should return a rows: [], etc.

    // XXX: should also return only a "totals" field if there's no drilldown
    if main_query.totals {
        let mut totals = result["totals"].take();

        // remove drilldown fields from totals
        for drilldown in main_query.drilldown.iter() {
            let name = drilldown.final_name();

            totals.remove(name);
        }

        processed.insert("totals", totals);
    }

    Ok(processed.into())
}
