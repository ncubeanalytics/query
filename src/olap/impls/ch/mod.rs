//! OLAP interface implementation for Clickhouse.

use std::collections::HashMap;
use std::fmt;

use crate::olap::OLAP;
use crate::parse::{MetricOp, Query};
use crate::schema::Schema;

mod util;

use util::*;

pub struct Clickhouse {}

impl OLAP for Clickhouse {
    fn run(query: &Query, schema: &Schema) -> String {
        unimplemented!()
    }
}
