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
use crate::{config::Config, olap::Olap};

mod util;

use util::*;

/// Query result key names.
/// Also used to build the response sent back to the caller.
mod res_key {
    pub const DATA: &str = "data";
    pub const TOTALS: &str = "totals";
}

#[derive(Debug, Clone)]
pub struct Clickhouse {
    http: HTTPClient,
    url: Url,
}

#[async_trait]
impl Olap for Clickhouse {
    async fn run(&self, extended_queries: &ExtendedQueries) -> Result<JsonValue> {
        let ch_query = ClickhouseQuery::build(extended_queries);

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
    pub fn new(config: &Config) -> Result<Clickhouse> {
        // url will be built manually. using parse just to create it
        let mut url = Url::parse("http://a").expect("impossible");

        url.set_host(Some(&config.clickhouse.host))
            .map_err(|_| Error::ch_http("could not set url host"))?;

        url.set_port(Some(config.clickhouse.port))
            .map_err(|_| Error::ch_http("could not set url port"))?;

        if let Some(u) = &config.clickhouse.user {
            url.set_username(u)
                .map_err(|_| Error::ch_http("could not set url user"))?;
        }

        url.set_password(config.clickhouse.password.as_deref())
            .map_err(|_| Error::ch_http("could not set url password"))?;

        // put the configured database in the headers
        let mut headers = HeaderMap::with_capacity(1);
        let db_header_value = HeaderValue::try_from(&config.clickhouse.database)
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
    let mut processed = json::object::Object::with_capacity(2);

    let data = result[res_key::DATA].take();

    processed.insert(res_key::DATA, data);

    if main_query.totals {
        let mut totals = result[res_key::TOTALS].take();

        // remove drilldown fields from totals
        for drilldown in main_query.drilldown.iter() {
            let name = drilldown.final_name();

            totals.remove(&name);
        }

        processed.insert(res_key::TOTALS, totals);
    }

    Ok(processed.into())
}
