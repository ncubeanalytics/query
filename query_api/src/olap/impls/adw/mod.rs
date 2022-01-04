//! OLAP interface implementation for AzureDW.

use async_trait::async_trait;
use json::JsonValue;

use lib::validate::ExtendedQueries;

use crate::{error::Result, olap::Olap};

pub struct AzureDW {}

#[async_trait]
impl Olap for AzureDW {
    async fn run(&self, extended_queries: &ExtendedQueries) -> Result<JsonValue> {
        todo!()
    }
}
