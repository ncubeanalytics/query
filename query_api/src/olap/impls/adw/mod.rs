//! OLAP interface implementation for AzureDW.
use async_trait::async_trait;
use bb8::PooledConnection;
use futures::stream::BoxStream;
use futures::stream::StreamExt;
use json::JsonValue;
use tracing::debug;

use tiberius::numeric::BigDecimal;
use tiberius::time::chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime};
use tiberius::FromSqlOwned;
use tiberius::{Client, ColumnData, Config, Row};
// use tokio::net::TcpStream;
// use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};
use crate::{error::Result, olap::Olap};
use lib::validate::ExtendedQueries;

mod sql_builder;

pub struct AzureDW {
    // ado_connection_string: String,
    pool: bb8::Pool<bb8_tiberius::ConnectionManager>,
    // client: Client<Compat<TcpStream>>,
}

#[async_trait]
impl Olap for AzureDW {
    async fn run(&self, extended_queries: &ExtendedQueries) -> Result<JsonValue> {
        // FIXME
        let table = "eshare_audit_log";
        let sql = sql_builder::build_sql(extended_queries, table);
        debug!("Built SQL query\n{}", sql);

        debug!("Getting a connection...");
        let mut client = self.client().await;
        debug!("Sending the query...");
        let (cols, row_stream) = query(&mut client, &sql).await;
        debug!("Got query response, turning to JSON...");
        Ok(row_stream_to_json_array(&cols, row_stream).await)
    }
}

impl AzureDW {
    // pub async fn new(ado_connection_string: &str) -> AzureDW {
    //     let config = Config::from_ado_string(ado_connection_string).unwrap();
    //
    //     let tcp = TcpStream::connect(config.get_addr()).await.unwrap();
    //     tcp.set_nodelay(true).unwrap();
    //
    //     let client = Client::connect(config, tcp.compat_write()).await.unwrap();
    //     AzureDW {
    //         ado_connection_string: ado_connection_string.to_owned(),
    //         client: Cell::new(client),
    //     }
    // }

    pub fn new(ado_connection_string: &str, pool_size: u32) -> AzureDW {
        let config = Config::from_ado_string(ado_connection_string).unwrap();

        let mgr = bb8_tiberius::ConnectionManager::build(config).unwrap();
        let pool = bb8::Pool::builder()
            .max_size(pool_size)
            .build_unchecked(mgr);

        AzureDW {
            // ado_connection_string: ado_connection_string.to_owned(),
            pool,
        }
    }

    pub async fn client(&self) -> PooledConnection<'_, bb8_tiberius::ConnectionManager> {
        self.pool.get().await.unwrap()
    }
}

async fn query<'a>(
    client: &'a mut PooledConnection<'_, bb8_tiberius::ConnectionManager>,
    sql: &str,
) -> (Vec<String>, BoxStream<'a, tiberius::Result<Row>>) {
    let mut stream = client.simple_query(sql).await.unwrap();

    let cols: Vec<String> = stream
        .columns()
        .await
        .unwrap()
        .unwrap()
        .iter()
        .map(|c| c.name().to_owned())
        .collect();

    (cols, stream.into_row_stream())
}

async fn row_stream_to_json_array(
    cols: &Vec<String>,
    mut row_stream: BoxStream<'_, tiberius::Result<Row>>,
) -> JsonValue {
    let mut rows_data = JsonValue::new_array();
    let mut row_count = 0;
    while let Some(Ok(row)) = row_stream.next().await {
        row_count += 1;
        rows_data
            .push(convert_row_to_json_object(cols, row))
            .unwrap()
    }
    rows_data
}

fn convert_row_to_json_object(cols: &Vec<String>, row: Row) -> JsonValue {
    let mut row_data = JsonValue::new_object();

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
                row_data[&cols[col_index]] = v.map(|v| v.into_owned()).into();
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
            ColumnData::Numeric(v) => {
                row_data[&cols[col_index]] = BigDecimal::from_sql_owned(ColumnData::Numeric(v))
                    .unwrap()
                    .map(|v| v.to_string())
                    .into();
            }
            ColumnData::DateTime(v) => {
                row_data[&cols[col_index]] = NaiveDateTime::from_sql_owned(ColumnData::DateTime(v))
                    .unwrap()
                    .map(|v| v.to_string())
                    .into();
            }
            ColumnData::DateTime2(v) => {
                row_data[&cols[col_index]] =
                    NaiveDateTime::from_sql_owned(ColumnData::DateTime2(v))
                        .unwrap()
                        .map(|v| v.to_string())
                        .into();
            }
            ColumnData::SmallDateTime(v) => {
                row_data[&cols[col_index]] =
                    NaiveDateTime::from_sql_owned(ColumnData::SmallDateTime(v))
                        .unwrap()
                        .map(|v| v.to_string())
                        .into();
            }
            ColumnData::Time(v) => {
                row_data[&cols[col_index]] = NaiveTime::from_sql_owned(ColumnData::Time(v))
                    .unwrap()
                    .map(|v| v.to_string())
                    .into();
            }
            ColumnData::Date(v) => {
                row_data[&cols[col_index]] = NaiveDate::from_sql_owned(ColumnData::Date(v))
                    .unwrap()
                    .map(|v| v.to_string())
                    .into();
            }
            ColumnData::DateTimeOffset(v) => {
                row_data[&cols[col_index]] =
                    DateTime::from_sql_owned(ColumnData::DateTimeOffset(v))
                        .unwrap()
                        .map(|v: DateTime<FixedOffset>| v.to_rfc3339())
                        .into();
            }
        };
        // row_data[&cols[col_index]] = converted_val.into();
    }
    row_data
}
