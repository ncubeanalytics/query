use async_trait::async_trait;
use json::JsonValue;

use lib::validate::ExtendedQueries;

use crate::error::Result;

pub mod impls;

#[async_trait]
pub trait Olap {
    async fn run(&self, extended_queries: &ExtendedQueries, table: &str) -> Result<JsonValue>;
}
