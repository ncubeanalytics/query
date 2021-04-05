//! Interface for the OLAP backend.

use crate::parse::Query;
use crate::schema::Schema;

pub mod impls;

pub trait OLAP {
    /// Run a given query and return the results.
    fn run(query: &Query, schema: &Schema) -> String;
}
