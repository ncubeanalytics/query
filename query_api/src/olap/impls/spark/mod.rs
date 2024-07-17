use async_trait::async_trait;
use json::{object::Object as JsonObject, Array as JsonArray, JsonValue};

use lib::validate::ExtendedQueries;
// use once_cell::sync::OnceCell;

use crate::config::SparkConfig;
use crate::olap::Olap;

use odbc_api::{
    buffers::TextRowSet,
    handles::StatementImpl,
    sys::{AttrConnectionPooling, AttrCpMatch},
    Connection, ConnectionOptions, Cursor, CursorImpl, CursorPolling, Environment,
    ResultSetMetadata, StatementConnection,
};

mod error;
mod sql;

pub use error::{Result, SparkError};

use self::sql::TotalsColumn;

const TOTALS: &str = "totals";
const ROWS: &str = "rows";
const ROW_COUNT: &str = "row_count";

type ResCursor<'l> = CursorImpl<StatementImpl<'l>>;

#[async_trait]
impl Olap for Spark {
    async fn run(
        &self,
        extended_queries: &ExtendedQueries,
        table: &str,
    ) -> crate::error::Result<JsonValue> {
        let conn = self.odbc.get_conn()?;

        let mut builder = sql::Builder::new();
        let sql_query = builder.build(extended_queries, table);
        let totals_column = sql_query.totals_column.clone();

        let mut json_response = JsonValue::Object(JsonObject::with_capacity(3));
        json_response[TOTALS] = json::object! {};
        json_response[ROWS] = json::array![];
        json_response[ROW_COUNT] = 0.into();

        let cursor = tokio::task::block_in_place(move || conn.into_cursor(sql_query.query, ()))
            .map_err(|cnerr| SparkError::from(cnerr.error))?;

        if let Some(cursor) = cursor {
            let has_drilldowns = !extended_queries
                .queries
                .last()
                .unwrap()
                .query
                .drilldown
                .is_empty();

            json_response = cursor_to_json(cursor, json_response, totals_column, has_drilldowns)?;
        };

        assert!(json_response.contains(TOTALS));
        assert!(json_response[TOTALS].is_object());
        assert!(json_response.contains(ROWS));
        assert!(json_response[ROWS].is_array());
        assert!(json_response.contains(ROW_COUNT));
        assert!(json_response[ROW_COUNT].is_number());

        Ok(json_response)
    }
}

pub struct Spark {
    odbc: ODBC,
}

impl Spark {
    pub fn new(config: SparkConfig) -> Result<Self> {
        Ok(Self {
            odbc: ODBC::new(config)?,
        })
    }
}

const BATCH_SIZE: usize = 5000;

fn cursor_to_json(
    mut cursor: ResCursor<'_>,
    mut json_response: JsonValue,
    totals_column: Option<TotalsColumn>,
    has_drilldown: bool,
) -> Result<JsonValue> {
    assert!(json_response.is_object());
    assert!(BATCH_SIZE > 1);

    // Get all column names and types.
    let columns = Columns::form_cursor(&mut cursor)?;
    assert!(!columns.names.is_empty());
    assert_eq!(columns.names.len(), columns.buf_descs.len());

    let buffer = ColumnarAnyBuffer::from_descs(BATCH_SIZE, columns.buf_descs.clone());
    let mut row_set = cursor.bind_buffer(buffer)?;

    if !has_drilldown {
        assert!(totals_column.is_none());
        // No drilldown means the query should return at most one row with totals.
        if let Some(batch) = row_set.fetch()? {
            if batch.num_rows() > 1 {
                return Err(SparkError::MultipleRowsNoDrilldown);
            }

            if batch.num_rows() == 0 {
                return Ok(json_response);
            }

            json_response[TOTALS] = row_to_json_object(batch, 0, &columns.names, None)?.into();
        }
    } else if let Some(totals_column) = totals_column {
        assert!(totals_column.index < columns.names.len());
        assert!(json_response[ROWS].is_array());

        let mut num_rows = 0;
        let mut totals_found = false;

        // Extract rows and totals separately.
        while let Some(batch) = row_set.fetch()? {
            let batch_num_rows = batch.num_rows();

            if batch_num_rows == 0 {
                break;
            }

            num_rows += batch_num_rows;

            for row_index in 0..batch_num_rows {
                let row_object = row_to_json_object(
                    batch,
                    row_index,
                    &columns.names,
                    Some(totals_column.index),
                )?;

                // Check if this is the totals row.
                let is_totals_row = match batch.column(totals_column.index) {
                    // GROUPING_ID columns are BIGINT, should never be NULL.
                    AnySlice::I64(values) => {
                        *values.get(row_index).unwrap() != totals_column.not_value
                    }
                    AnySlice::NullableI64(nvalues) => {
                        let (values, nulls) = nvalues.raw_values();

                        if *nulls.get(row_index).unwrap() == NULL_DATA {
                            return Err(SparkError::TotalsColumnNull);
                        }

                        values[row_index] != totals_column.not_value
                    }

                    _ => return Err(SparkError::UnexpectedTotalsColumnType),
                };

                if is_totals_row {
                    // There must only be 1.
                    if totals_found {
                        return Err(SparkError::MultipleTotalRows);
                    }

                    json_response[TOTALS] = row_object.into();
                    num_rows -= 1;
                    totals_found = true;

                    continue;
                }

                // This only fails when the json entry is not an array.
                json_response[ROWS].push(row_object).unwrap();
            }
        }

        // Totals must be in the result set.
        if !totals_found {
            return Err(SparkError::MissingTotals);
        }

        json_response[ROW_COUNT] = num_rows.into();
    } else {
        // Extract only rows.
        let mut num_rows = 0;

        while let Some(batch) = row_set.fetch()? {
            let batch_num_rows = batch.num_rows();

            if batch_num_rows == 0 {
                break;
            }

            num_rows += batch_num_rows;

            for row_index in 0..batch_num_rows {
                json_response[ROWS]
                    .push(row_to_json_object(batch, row_index, &columns.names, None)?)
                    .unwrap();
            }
        }

        json_response[ROW_COUNT] = num_rows.into();
    }

    Ok(json_response)
}

fn row_to_json_object(
    batch: &ColumnarBuffer<AnyBuffer>,
    row_index: usize,
    column_names: &[String],
    skip_col_index: Option<usize>,
) -> Result<JsonObject> {
    let col_len = column_names.len();
    assert_eq!(col_len, batch.num_cols());

    let mut obj = JsonObject::with_capacity(col_len);

    for column_index in 0..col_len {
        if let Some(skip_index) = skip_col_index {
            if skip_index == column_index {
                continue;
            }
        }

        obj[&column_names[column_index]] = match batch.column(column_index) {
            AnySlice::Text(text_col) => text_col
                .get(row_index)
                .map(|s| std::str::from_utf8(s).unwrap())
                .into(),
            AnySlice::WText(text_col) => text_col
                .get(row_index)
                .map(|s| String::from_utf16(s).unwrap())
                .unwrap()
                .into(),
            AnySlice::Binary(bin_col) => bin_col.get(row_index).map(|b| base64::encode(b)).into(),

            AnySlice::Date(date_col) => sql_to_json_with(date_col, row_index, sql_date_to_json),
            AnySlice::NullableDate(ndate_col) => {
                sql_to_json_null_or(ndate_col, row_index, sql_date_to_json)
            }

            AnySlice::Time(time_col) => sql_to_json_with(time_col, row_index, sql_time_to_json),
            AnySlice::NullableTime(ts_col) => {
                sql_to_json_null_or(ts_col, row_index, sql_time_to_json)
            }

            AnySlice::Timestamp(ts_col) => {
                sql_to_json_with(ts_col, row_index, sql_timestamp_to_json)
            }
            AnySlice::NullableTimestamp(nts_col) => {
                sql_to_json_null_or(nts_col, row_index, sql_timestamp_to_json)
            }

            AnySlice::F64(f64_col) => sql_to_json_with(f64_col, row_index, to_string_json),
            AnySlice::NullableF64(nf64_col) => {
                sql_to_json_null_or(nf64_col, row_index, to_string_json)
            }

            AnySlice::F32(f32_col) => sql_to_json_with(f32_col, row_index, to_string_json),
            AnySlice::NullableF32(nf32_col) => {
                sql_to_json_null_or(nf32_col, row_index, to_string_json)
            }

            AnySlice::I8(i8_col) => sql_to_json_with(i8_col, row_index, |i| i.to_string().into()),
            AnySlice::NullableI8(ni8_col) => {
                sql_to_json_null_or(ni8_col, row_index, to_string_json)
            }

            AnySlice::I16(i16_col) => sql_to_json_with(i16_col, row_index, to_string_json),
            AnySlice::NullableI16(ni16_col) => {
                sql_to_json_null_or(ni16_col, row_index, to_string_json)
            }

            AnySlice::I32(i32_col) => sql_to_json_with(i32_col, row_index, to_string_json),
            AnySlice::NullableI32(ni32_col) => {
                sql_to_json_null_or(ni32_col, row_index, to_string_json)
            }

            AnySlice::I64(i64_col) => sql_to_json_with(i64_col, row_index, to_string_json),
            AnySlice::NullableI64(ni64_col) => {
                sql_to_json_null_or(ni64_col, row_index, to_string_json)
            }

            AnySlice::U8(u8_col) => sql_to_json_with(u8_col, row_index, to_string_json),
            AnySlice::NullableU8(nu8_col) => {
                sql_to_json_null_or(nu8_col, row_index, to_string_json)
            }

            AnySlice::Bit(bit_col) => sql_to_json_with(bit_col, row_index, |b| b.as_bool().into()),
            AnySlice::NullableBit(nbit_col) => {
                sql_to_json_null_or(nbit_col, row_index, |b| b.as_bool().into())
            }
        };
    }

    Ok(obj)
}

fn sql_to_json_with<T, F>(col_values: &[T], row_index: usize, with: F) -> JsonValue
where
    F: Fn(&T) -> JsonValue,
{
    let value = col_values.get(row_index).unwrap();
    with(value)
}

fn sql_to_json_null_or<T, F>(col_values: NullableSlice<'_, T>, row_index: usize, or: F) -> JsonValue
where
    F: Fn(&T) -> JsonValue,
{
    let (values, nulls) = col_values.raw_values();

    if *nulls.get(row_index).unwrap() == NULL_DATA {
        json::Null
    } else {
        let value = values.get(row_index).unwrap();
        or(value)
    }
}

fn sql_date_to_json(date: &Date) -> JsonValue {
    let ndate =
        NaiveDate::from_ymd_opt(date.year as i32, date.month as u32, date.day as u32).unwrap();

    ndate.to_string().into()
}

fn sql_time_to_json(time: &Time) -> JsonValue {
    let ntime =
        NaiveTime::from_hms_opt(time.hour as u32, time.minute as u32, time.second as u32).unwrap();

    ntime.to_string().into()
}

fn to_string_json<T>(val: &T) -> JsonValue
where
    T: ToString,
{
    val.to_string().into()
}

fn sql_timestamp_to_json(ts: &Timestamp) -> JsonValue {
    let ndate = NaiveDate::from_ymd_opt(ts.year as i32, ts.month as u32, ts.day as u32).unwrap();
    // The fraction seems to be nanoseconds: https://stackoverflow.com/a/33625993/3017749
    let ntime = NaiveTime::from_hms_opt(ts.hour as u32, ts.minute as u32, ts.second as u32)
        .unwrap()
        .with_nanosecond(ts.fraction)
        .unwrap();
    let nts = NaiveDateTime::new(ndate, ntime);

    nts.to_string().into()
}

/// Names and buf_descs (column data types) are separate because we use the list
/// of buf descs separately.
struct Columns {
    names: Vec<String>,
    buf_descs: Vec<BufferDesc>,
}

impl Columns {
    // The second example on this page describes how to extract BufferDescs from
    // column data types:
    // https://docs.rs/odbc-api/latest/odbc_api/buffers/struct.ColumnarBuffer.html
    fn form_cursor(cursor: &mut ResCursor<'_>) -> Result<Self> {
        let col_len = cursor.num_result_cols()?;

        // The first column is the bookmark.
        if col_len <= 1 {
            return Err(SparkError::ResNoColumns);
        }

        let mut columns = Self {
            names: Vec::with_capacity(col_len as usize),
            buf_descs: Vec::with_capacity(col_len as usize),
        };

        let mut col_desc = ColumnDescription::default();

        // The first column is the bookmark.
        for i in 1..=col_len as u16 {
            cursor.describe_col(i, &mut col_desc)?;

            let name = col_desc.name_to_string()?;

            if name.is_empty() {
                return Err(SparkError::NoColumnName);
            }

            let data_type = col_desc.data_type;
            let nullable = matches!(
                col_desc.nullability,
                Nullability::Unknown | Nullability::Nullable
            );

            let buf_desc = BufferDesc::from_data_type(data_type, nullable)
                .unwrap_or(BufferDesc::Text { max_str_len: 256 });

            columns.names.push(name);
            columns.buf_descs.push(buf_desc);
        }

        assert_eq!(columns.names.len(), columns.buf_descs.len());

        Ok(columns)
    }
}

#[derive(Clone)]
struct ODBC {
    /// The ODBC environment that handles connection pooling and we can request
    /// connections from.
    env: Environment,

    /// Keep the connection string that we use to get a connection from the ODBC
    /// manager. Since we rely on it for pooling we are going to request a connection
    /// every time we need it. If the manager has one open and available it will
    /// pass it to us, otherwise will open a new one.
    conn_string: String,
}

impl ODBC {
    fn new(config: SparkConfig) -> Result<Self> {
        Self::activate_connection_pooling()?;

        let mut env = Environment::new()?;
        env.set_connection_pooling_matching(AttrCpMatch::Strict)?;

        Ok(Self {
            env,
            conn_string: config.odbc_connection_string,
        })
    }

    /// This must be done only once per process, before creating any new Environments.
    /// More details:
    /// https://docs.rs/odbc-api/latest/odbc_api/guide/index.html#connection-pooling
    fn activate_connection_pooling() -> Result<()> {
        unsafe {
            Environment::set_connection_pooling(AttrConnectionPooling::DriverAware)
                .map_err(Into::into)
        }
    }

    fn get_conn(&self) -> Result<Connection> {
        self.env
            .connect_with_connection_string(&self.conn_string, ConnectionOptions::default())
            .map_err(Into::into)
    }
}
