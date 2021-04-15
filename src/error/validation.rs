use std::error::Error;
use std::fmt;

use crate::parse::MetricOp;

pub type ValidationResult<T> = std::result::Result<T, Vec<ValidationError>>;

#[derive(Debug)]
pub enum ValidationError {
    SchemaNotFound {
        schema_id: i64,
    },
    MetricSchemaFieldNotFound {
        metric_op_name: String,
        field_name: String,
        schema_id: i64,
    },
    DrilldownSchemaFieldNotFound {
        field_name: String,
        schema_id: i64,
    },
}

impl ValidationError {
    pub fn schema_not_found(schema_id: i64) -> ValidationError {
        ValidationError::SchemaNotFound { schema_id }
    }

    pub fn metric_schema_field_not_found(
        op: &MetricOp,
        field_name: &str,
        schema_id: i64,
    ) -> ValidationError {
        ValidationError::MetricSchemaFieldNotFound {
            metric_op_name: op.name(),
            field_name: field_name.to_string(),
            schema_id,
        }
    }

    pub fn drilldown_schema_field_not_found(field_name: &str, schema_id: i64) -> ValidationError {
        ValidationError::DrilldownSchemaFieldNotFound {
            field_name: field_name.to_string(),
            schema_id,
        }
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ValidationError::*;

        match self {
            SchemaNotFound { schema_id } => write!(f, "Schema with id {} not found", schema_id),
            MetricSchemaFieldNotFound {
                metric_op_name,
                field_name,
                schema_id,
            } => write!(
                f,
                "{} metric field \"{}\" not found in schema {}",
                metric_op_name, field_name, schema_id
            ),
            DrilldownSchemaFieldNotFound {
                field_name,
                schema_id,
            } => write!(
                f,
                "Drilldown field \"{}\" not found in schema {}",
                field_name, schema_id
            ),
        }
    }
}

impl Error for ValidationError {}
