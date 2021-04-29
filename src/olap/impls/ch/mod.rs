//! OLAP interface implementation for Clickhouse.

use std::convert::TryFrom;
use std::sync::Arc;

use json::JsonValue;
use reqwest::{
    header::{HeaderMap, HeaderValue},
    Client as HTTPClient,
};
use tracing::error;
use url::Url;

use crate::config::Config;
use crate::error::{Error, Result};
use crate::parse::Query;
use crate::schema::Schema;

mod util;

use util::*;

/// Default JSON response array capacity.
const DEF_RES_CAP: usize = 128;

#[derive(Debug)]
pub struct Clickhouse {
    http: HTTPClient,
    url: Url,
}

impl Clickhouse {
    pub fn new(config: Arc<Config>) -> Result<Clickhouse> {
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

        url.set_password(config.clickhouse.password.as_ref().map(String::as_str))
            .map_err(|_| Error::ch_http("could not set url password"))?;

        // put the configured database in the headers
        let mut headers = HeaderMap::with_capacity(1);
        let db_header_value = HeaderValue::try_from(&config.clickhouse.database)
            .map_err(|_| Error::ch_http("could not set database header"))?;
        headers.insert("X-ClickHouse-Database", db_header_value);

        let http = HTTPClient::builder().default_headers(headers).build()?;

        Ok(Clickhouse { http, url })
    }

    pub async fn run(&self, query: &Query, schema: &Schema) -> Result<JsonValue> {
        let query = ClickhouseQuery::from((query, schema));

        //println!("\n{}\n{:#?}\n", query.sql, query.params);

        self.send_query(query).await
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

            return Err(Error::Internal);
        }

        parse_ndjson(&body_text)
    }
}

fn parse_ndjson(raw_ndjson: &str) -> Result<JsonValue> {
    let mut array = Vec::with_capacity(DEF_RES_CAP);

    for line in raw_ndjson.lines() {
        array.push(json::parse(line)?);
    }

    Ok(JsonValue::Array(array))
}
