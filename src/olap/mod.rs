//! Interface for the OLAP backend.

use crate::parse::Query;

pub trait OLAP {
    /// Run a given query and return the results.
    fn run(query: &Query) -> String;
}
