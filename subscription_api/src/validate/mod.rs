use lib::query::Query;
use lib::schema::Schema;

pub mod error;

use error::ValidationResult;

pub fn validate_query(query: &Query, schema: &Schema) -> ValidationResult<()> {
    Ok(())
}
