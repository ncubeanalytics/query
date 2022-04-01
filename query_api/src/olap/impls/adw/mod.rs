//! OLAP interface implementation for AzureDW.
use async_trait::async_trait;
use deadpool::managed::PoolConfig;
use futures::stream::BoxStream;
use futures::stream::StreamExt;
use json::JsonValue;
use rand::distributions::Alphanumeric;
use rand::Rng;
use std::borrow::Cow;
use tracing::debug;

use crate::olap::Olap;
use lib::validate::ExtendedQueries;
use tiberius::numeric::BigDecimal;
use tiberius::time::chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime};
use tiberius::FromSqlOwned;
use tiberius::{ColumnData, Row};

mod error;
mod pool;
mod sql_builder;

pub use error::AzureDWError;
use error::Result;
use pool::{create_pool, Pool, PooledClient};

const DEFAULT_NUMBER_OF_JSON_ROWS: usize = 32;

pub struct AzureDW {
    pool: Pool,
}

fn random_string(len: usize) -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(len)
        .map(char::from)
        .collect::<String>()
}

#[async_trait]
impl Olap for AzureDW {
    async fn run(
        &self,
        extended_queries: &ExtendedQueries,
        table: &str,
    ) -> crate::error::Result<JsonValue> {
        debug!("Building SQL query...");

        // give a unique name to avoid collision with user supplied columns
        // XXX: replace with a simple appending of _
        let totals_column_identifier = "is_totals_".to_owned() + &random_string(7);
        let sql = sql_builder::build_sql(extended_queries, table, &totals_column_identifier);
        debug!("Built SQL query\n{}", sql);

        debug!("Getting a connection...");
        let mut client = self.client().await?;
        debug!("Sending the query...");
        let (cols, row_stream) = query(&mut client, &sql).await?;
        debug!("Got query response, turning to JSON...");

        let non_metric_cols: Vec<String> = extended_queries
            .queries
            .last()
            .unwrap()
            .query
            .drilldown
            .iter()
            .map(|c| c.final_name().to_owned())
            .collect();
        let cols_classified: Vec<(String, bool)> = cols
            .into_iter()
            .map(|c| {
                let is_non_metric = non_metric_cols.contains(&c);
                (c, is_non_metric)
            })
            .collect();
        let (rows_json, totals_json) = row_stream_to_json_array(
            &cols_classified,
            row_stream,
            Some(&totals_column_identifier),
        )
        .await?;

        let mut json_response = JsonValue::Object(json::object::Object::with_capacity(3));
        if !totals_json.is_empty() {
            json_response["totals"] = totals_json;
        }
        if !rows_json.is_empty() {
            json_response["row_count"] = rows_json.len().into();
            json_response["rows"] = rows_json;
        }

        Ok(json_response)
    }
}

impl AzureDW {
    pub fn new(ado_connection_string: &str, pool_size: usize) -> Result<AzureDW> {
        let pool = create_pool(ado_connection_string, PoolConfig::new(pool_size));
        Ok(AzureDW { pool })
    }

    pub async fn client(&self) -> Result<PooledClient> {
        Ok(self.pool.get().await?)
    }
}

/// Returns a list of column names and a stream of rows.
async fn query<'a>(
    client: &'a mut PooledClient,
    sql: &str,
) -> Result<(Vec<String>, BoxStream<'a, tiberius::Result<Row>>)> {
    let mut query_stream = client.simple_query(sql).await?;

    let cols: Vec<String> = query_stream
        .columns()
        .await?
        .ok_or_else(|| {
            error::AzureDWError::QueryOrServer(error::QueryOrServerError::Other(
                "Expected tiberius query to contain column names".to_owned(),
            ))
        })?
        .iter()
        .map(|c| c.name().to_owned())
        .collect();

    Ok((cols, query_stream.into_row_stream()))
}

async fn row_stream_to_json_array(
    cols: &[(String, bool)],
    mut row_stream: BoxStream<'_, tiberius::Result<Row>>,
    totals_column_identifier: Option<&str>,
) -> Result<(JsonValue, JsonValue)> {
    let mut rows_data = JsonValue::Array(Vec::with_capacity(DEFAULT_NUMBER_OF_JSON_ROWS));
    let mut totals = JsonValue::Object(json::object::Object::with_capacity(1));
    let totals_column_index = match totals_column_identifier {
        Some(s) => cols.iter().position(|c| c.0 == s),
        None => None,
    };
    while let Some(Ok(row)) = row_stream.next().await {
        let (row_data, is_totals_row) = convert_row_to_json_object(cols, row, totals_column_index)?;
        if is_totals_row {
            totals = row_data
        } else {
            rows_data
                .push(row_data)
                .expect("Expected to push to array but object was not an array")
        }
    }
    Ok((rows_data, totals))
}

fn convert_row_to_json_object(
    cols: &[(String, bool)],
    row: Row,
    totals_column_index: Option<usize>,
) -> Result<(JsonValue, bool)> {
    let mut row_data = JsonValue::Object(json::object::Object::with_capacity(cols.len()));
    let mut is_totals_row = false;

    for (col_index, val) in row.into_iter().enumerate() {
        if totals_column_index.is_some() && col_index == totals_column_index.unwrap() {
            match val {
                ColumnData::Bit(v) => {
                    if v.expect("expected a boolean value from the totals column, found NULL") {
                        is_totals_row = true;
                        // remove all existing non metric keys
                        for (col, is_non_metric) in cols {
                            if *is_non_metric {
                                row_data.remove(col);
                            }
                        }
                    }
                }
                _ => {
                    panic!(
                        "expected a boolean value from the totals column, found {:#?}",
                        val
                    )
                }
            }
        } else {
            let (col_name, col_is_non_metric) = &cols[col_index];
            if is_totals_row && *col_is_non_metric {
                continue;
            }
            match val {
                ColumnData::U8(v) => {
                    row_data[col_name] = v.map(|v| v.to_string()).into();
                }
                ColumnData::I16(v) => {
                    row_data[col_name] = v.map(|v| v.to_string()).into();
                }
                ColumnData::I32(v) => {
                    row_data[col_name] = v.map(|v| v.to_string()).into();
                }
                ColumnData::I64(v) => {
                    row_data[col_name] = v.map(|v| v.to_string()).into();
                }
                ColumnData::F32(v) => {
                    row_data[col_name] = v.map(|v| v.to_string()).into();
                }
                ColumnData::F64(v) => {
                    row_data[col_name] = v.map(|v| v.to_string()).into();
                }
                ColumnData::Bit(v) => {
                    row_data[col_name] = v.into();
                }
                ColumnData::String(v) => {
                    row_data[col_name] = v.map(Cow::into_owned).into();
                }
                ColumnData::Guid(v) => {
                    row_data[col_name] = v.map(|uuid| uuid.to_hyphenated().to_string()).into();
                }
                ColumnData::Xml(v) => {
                    row_data[col_name] = v.map(|v| v.into_owned().into_string()).into();
                }
                ColumnData::Binary(v) => {
                    row_data[col_name] = v.map(|v| base64::encode(v.into_owned())).into();
                }
                m @ ColumnData::Numeric(_) => {
                    // we aren't using rust_decimal because it does not support the maximum number
                    // ranges supported by clickhouse and azure dw
                    row_data[col_name] =
                        BigDecimal::from_sql_owned(m)?.map(|v| v.to_string()).into();
                }
                m @ ColumnData::DateTime(_) => {
                    row_data[col_name] = NaiveDateTime::from_sql_owned(m)?
                        .map(|v| v.to_string())
                        .into();
                }
                m @ ColumnData::DateTime2(_) => {
                    row_data[col_name] = NaiveDateTime::from_sql_owned(m)?
                        .map(|v| v.to_string())
                        .into();
                }
                m @ ColumnData::SmallDateTime(_) => {
                    row_data[col_name] = NaiveDateTime::from_sql_owned(m)?
                        .map(|v| v.to_string())
                        .into();
                }
                m @ ColumnData::Time(_) => {
                    row_data[col_name] =
                        NaiveTime::from_sql_owned(m)?.map(|v| v.to_string()).into();
                }
                m @ ColumnData::Date(_) => {
                    row_data[col_name] =
                        NaiveDate::from_sql_owned(m)?.map(|v| v.to_string()).into();
                }
                m @ ColumnData::DateTimeOffset(_) => {
                    row_data[col_name] = DateTime::from_sql_owned(m)?
                        .map(|v: DateTime<FixedOffset>| v.to_rfc3339())
                        .into();
                }
            };
        }
    }

    Ok((row_data, is_totals_row))
}
