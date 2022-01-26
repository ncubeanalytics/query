//! OLAP interface implementation for AzureDW.
use async_trait::async_trait;
use bb8::PooledConnection;
use futures::stream::BoxStream;
use futures::stream::StreamExt;
use json::JsonValue;
use tracing::debug;

use crate::olap::Olap;
use lib::validate::ExtendedQueries;
use tiberius::numeric::BigDecimal;
use tiberius::time::chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime};
use tiberius::FromSqlOwned;
use tiberius::{ColumnData, Row};

mod error;
mod sql_builder;

pub use error::AzureDWError;
use error::Result;

const EXPECTED_NUMBER_OF_JSON_ROWS: usize = 32;

pub struct AzureDW {
    pool: bb8::Pool<bb8_tiberius::ConnectionManager>,
}

#[async_trait]
impl Olap for AzureDW {
    async fn run(
        &self,
        extended_queries: &ExtendedQueries,
        table: &str,
    ) -> crate::error::Result<JsonValue> {
        debug!("Building SQL query...");
        let sql = sql_builder::build_sql(extended_queries, table);
        debug!("Built SQL query\n{}", sql);

        debug!("Getting a connection...");
        let mut client = self.client().await?;
        debug!("Sending the query...");
        let (cols, row_stream) = query(&mut client, &sql).await?;
        debug!("Got query response, turning to JSON...");
        let (_, rows_json) = row_stream_to_json_array(&cols, row_stream).await?;
        Ok(json::object! {data: rows_json})
    }
}

impl AzureDW {
    pub fn new(ado_connection_string: &str, pool_size: u32) -> Result<AzureDW> {
        let mgr = bb8_tiberius::ConnectionManager::build(ado_connection_string)?;
        let pool = bb8::Pool::builder()
            .max_size(pool_size)
            .build_unchecked(mgr);

        Ok(AzureDW { pool })
    }

    pub async fn client(&self) -> Result<PooledConnection<'_, bb8_tiberius::ConnectionManager>> {
        Ok(self.pool.get().await?)
    }
}

async fn query<'a>(
    client: &'a mut PooledConnection<'_, bb8_tiberius::ConnectionManager>,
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
    cols: &[String],
    mut row_stream: BoxStream<'_, tiberius::Result<Row>>,
) -> Result<(i32, JsonValue)> {
    let mut rows_data = JsonValue::Array(Vec::with_capacity(EXPECTED_NUMBER_OF_JSON_ROWS));
    let mut row_count = 0;
    while let Some(Ok(row)) = row_stream.next().await {
        row_count += 1;
        rows_data
            .push(convert_row_to_json_object(cols, row)?)
            .expect("Expected to push to array but object was not an array")
    }
    Ok((row_count, rows_data))
}

fn convert_row_to_json_object(cols: &[String], row: Row) -> Result<JsonValue> {
    let mut row_data = JsonValue::Object(json::object::Object::with_capacity(cols.len()));

    for (col_index, val) in row.into_iter().enumerate() {
        match val {
            ColumnData::U8(v) => {
                row_data[&cols[col_index]] = v.into();
            }
            ColumnData::I16(v) => {
                row_data[&cols[col_index]] = v.into();
            }
            ColumnData::I32(v) => {
                row_data[&cols[col_index]] = v.into();
            }
            ColumnData::I64(v) => {
                row_data[&cols[col_index]] = v.into();
            }
            ColumnData::F32(v) => {
                row_data[&cols[col_index]] = v.into();
            }
            ColumnData::F64(v) => {
                row_data[&cols[col_index]] = v.into();
            }
            ColumnData::Bit(v) => {
                row_data[&cols[col_index]] = v.into();
            }
            ColumnData::String(v) => {
                row_data[&cols[col_index]] = v.map(std::borrow::Cow::into_owned).into();
            }
            ColumnData::Guid(v) => {
                row_data[&cols[col_index]] = v.map(|uuid| uuid.to_hyphenated().to_string()).into();
            }
            ColumnData::Xml(v) => {
                row_data[&cols[col_index]] = v.map(|v| v.into_owned().into_string()).into();
            }
            ColumnData::Binary(v) => {
                row_data[&cols[col_index]] = v.map(|v| base64::encode(v.into_owned())).into();
            }
            m @ ColumnData::Numeric(_) => {
                // we aren't using rust_decimal because it does not support the maximum number
                // ranges supported by clickhouse and azure dw
                row_data[&cols[col_index]] =
                    BigDecimal::from_sql_owned(m)?.map(|v| v.to_string()).into();
            }
            m @ ColumnData::DateTime(_) => {
                row_data[&cols[col_index]] = NaiveDateTime::from_sql_owned(m)?
                    .map(|v| v.to_string())
                    .into();
            }
            m @ ColumnData::DateTime2(_) => {
                row_data[&cols[col_index]] = NaiveDateTime::from_sql_owned(m)?
                    .map(|v| v.to_string())
                    .into();
            }
            m @ ColumnData::SmallDateTime(_) => {
                row_data[&cols[col_index]] = NaiveDateTime::from_sql_owned(m)?
                    .map(|v| v.to_string())
                    .into();
            }
            m @ ColumnData::Time(_) => {
                row_data[&cols[col_index]] =
                    NaiveTime::from_sql_owned(m)?.map(|v| v.to_string()).into();
            }
            m @ ColumnData::Date(_) => {
                row_data[&cols[col_index]] =
                    NaiveDate::from_sql_owned(m)?.map(|v| v.to_string()).into();
            }
            m @ ColumnData::DateTimeOffset(_) => {
                row_data[&cols[col_index]] = DateTime::from_sql_owned(m)?
                    .map(|v: DateTime<FixedOffset>| v.to_rfc3339())
                    .into();
            }
        };
    }
    Ok(row_data)
}
