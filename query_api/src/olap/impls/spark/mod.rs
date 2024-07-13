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
    mut cursor: CursorImpl<StatementConnection<'_>>,
    mut json_response: JsonValue,
    totals_column: Option<TotalsColumn>,
    has_drilldown: bool,
) -> Result<JsonValue> {
    assert!(json_response.is_object());
    assert!(BATCH_SIZE > 1);

    let column_names: Vec<String> = cursor
        .column_names()?
        .collect::<core::result::Result<_, _>>()?;

    let mut buffer = TextRowSet::for_cursor(BATCH_SIZE, &mut cursor, None)?;
    let mut row_set = cursor.bind_buffer(buffer);

    if !has_drilldown {
        assert!(totals_column.is_none());
        // No drilldown means the query should return at most one row with totals.
    } else if let Some(totals_column) = totals_column {
    } else {
    }

    Ok(json_response)
}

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
