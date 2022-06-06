use std::error::Error;
use std::fmt;

use chrono::format::ParseError as TimestampParseError;
use serde::Serialize;

use crate::schema::DataType;

use super::SourceKind;

pub type ValidationResult<T> = Result<T, ValidationError>;
pub type ValidationListResult<T> = Result<T, Vec<ValidationError>>;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", tag = "error", content = "details")]
pub enum ValidationError {
    SchemaNotFound {
        schema_id: i32,
    },
    SchemaNoRevisions {
        schema_id: i32,
    },
    SchemaNotConfigured {
        schema_id: i32,
    },
    NoMetricsOrDrilldown,
    MetricFieldNotFound {
        metric_name: String,
        field_name: String,
        source_kind: SourceKind,
    },
    MetricFieldInvalidDataType {
        metric_name: String,
        field_name: String,
        expected: Vec<DataType>,
        got: DataType,
    },
    /// Used with metric ops that take a list of fields and need to have at
    /// least 1 field.
    MetricNoFields {
        metric_name: String,
    },
    MetricOpNotImplemented {
        metric_name: String,
        op_name: String,
    },
    QuantileOutsideRange {
        metric_name: String,
        fraction: f32,
    },
    DrilldownFieldNotFound {
        drilldown_name: String,
        field_name: String,
        source_kind: SourceKind,
    },
    /// Used for metrics and drilldown.
    DuplicateColumnName {
        name: String,
    },
    FilterCombinatorField {
        filter_kind: String,
        field_name: String,
    },
    FilterCombinatorSize {
        filter_kind: String,
    },
    FilterMissingField {
        filter_kind: String,
    },
    FilterFieldNotFound {
        filter_kind: String,
        field_name: String,
        source_kind: SourceKind,
    },
    FilterFieldInvalidDataType {
        filter_kind: String,
        field_name: String,
        expected: Vec<DataType>,
        got: DataType,
    },
    FilterValueInvalidDataType {
        filter_kind: String,
        field_name: String,
        expected: DataType,
        source_kind: SourceKind,
    },
    FilterInvalidTimestampValue {
        filter_kind: String,
        field_name: String,
        value: String,
        #[serde(skip_serializing)]
        err: TimestampParseError,
        source_kind: SourceKind,
    },
    FilterInEmpty,
    ColumnNotFound {
        name: String,
    },
    /// Used for column names in `query.columns`.
    DuplicateOrderedColumn {
        name: String,
    },
    SortFieldNotFound {
        name: String,
    },
    DuplicateSortField {
        name: String,
    },
    SubqueryTotals,
    ZeroLimit,
}

impl ValidationError {
    pub fn schema_not_found(schema_id: i32) -> ValidationError {
        ValidationError::SchemaNotFound { schema_id }
    }

    pub fn schema_no_revisions(schema_id: i32) -> ValidationError {
        ValidationError::SchemaNoRevisions { schema_id }
    }

    pub fn schema_not_configured(schema_id: i32) -> ValidationError {
        ValidationError::SchemaNotConfigured { schema_id }
    }

    pub fn metric_field_not_found(
        metric_name: &str,
        field_name: &str,
        source_kind: SourceKind,
    ) -> ValidationError {
        ValidationError::MetricFieldNotFound {
            metric_name: metric_name.to_owned(),
            field_name: field_name.to_owned(),
            source_kind,
        }
    }

    pub fn metric_field_invalid_type(
        metric_name: &str,
        field_name: &str,
        expected: Vec<DataType>,
        got: DataType,
    ) -> ValidationError {
        ValidationError::MetricFieldInvalidDataType {
            metric_name: metric_name.to_owned(),
            field_name: field_name.to_owned(),
            expected,
            got,
        }
    }

    pub fn metric_no_fields(metric_name: &str) -> ValidationError {
        ValidationError::MetricNoFields {
            metric_name: metric_name.to_owned(),
        }
    }

    pub fn metric_op_not_implemented(metric_name: &str, op_name: &str) -> ValidationError {
        ValidationError::MetricOpNotImplemented {
            metric_name: metric_name.to_owned(),
            op_name: op_name.to_owned(),
        }
    }

    pub fn quantile_range(metric_name: &str, fraction: f32) -> ValidationError {
        ValidationError::QuantileOutsideRange {
            metric_name: metric_name.to_owned(),
            fraction,
        }
    }

    pub fn drilldown_field_not_found(
        drilldown_name: &str,
        field_name: &str,
        source_kind: SourceKind,
    ) -> ValidationError {
        ValidationError::DrilldownFieldNotFound {
            drilldown_name: drilldown_name.to_owned(),
            field_name: field_name.to_owned(),
            source_kind,
        }
    }

    pub fn duplicate_column(name: &str) -> ValidationError {
        ValidationError::DuplicateColumnName {
            name: name.to_owned(),
        }
    }

    pub fn filter_combinator_field(filter_kind: &str, field_name: &str) -> ValidationError {
        ValidationError::FilterCombinatorField {
            filter_kind: filter_kind.to_owned(),
            field_name: field_name.to_owned(),
        }
    }

    pub fn filter_combinator_size(filter_kind: &str) -> ValidationError {
        ValidationError::FilterCombinatorSize {
            filter_kind: filter_kind.to_owned(),
        }
    }

    pub fn filter_missing_field(filter_kind: &str) -> ValidationError {
        ValidationError::FilterMissingField {
            filter_kind: filter_kind.to_owned(),
        }
    }

    pub fn filter_field_not_found(
        filter_kind: &str,
        field_name: &str,
        source_kind: SourceKind,
    ) -> ValidationError {
        ValidationError::FilterFieldNotFound {
            filter_kind: filter_kind.to_owned(),
            field_name: field_name.to_owned(),
            source_kind,
        }
    }

    pub fn filter_field_invalid_type(
        filter_kind: &str,
        field_name: &str,
        expected: Vec<DataType>,
        got: DataType,
    ) -> ValidationError {
        ValidationError::FilterFieldInvalidDataType {
            filter_kind: filter_kind.to_owned(),
            field_name: field_name.to_owned(),
            expected,
            got,
        }
    }

    pub fn filter_value_type(
        filter_kind: &str,
        field_name: &str,
        expected: DataType,
        source_kind: SourceKind,
    ) -> ValidationError {
        ValidationError::FilterValueInvalidDataType {
            filter_kind: filter_kind.to_owned(),
            field_name: field_name.to_owned(),
            expected,
            source_kind,
        }
    }

    pub fn filter_invalid_timestamp(
        filter_kind: &str,
        field_name: &str,
        value: &str,
        err: TimestampParseError,
        source_kind: SourceKind,
    ) -> ValidationError {
        ValidationError::FilterInvalidTimestampValue {
            filter_kind: filter_kind.to_owned(),
            field_name: field_name.to_owned(),
            value: value.to_owned(),
            err,
            source_kind,
        }
    }

    pub fn column_not_found(name: &str) -> ValidationError {
        ValidationError::ColumnNotFound {
            name: name.to_owned(),
        }
    }

    pub fn duplicate_ordered_column(name: &str) -> ValidationError {
        ValidationError::DuplicateOrderedColumn {
            name: name.to_owned(),
        }
    }

    pub fn sort_not_found(name: &str) -> ValidationError {
        ValidationError::SortFieldNotFound {
            name: name.to_owned(),
        }
    }

    pub fn duplicate_sort(name: &str) -> ValidationError {
        ValidationError::DuplicateSortField {
            name: name.to_owned(),
        }
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ValidationError::*;

        match self {
            SchemaNotFound { schema_id } => write!(f, "Schema '{}' not found", schema_id),
            SchemaNoRevisions { schema_id } => {
                write!(f, "Schema with id {} has no revisions", schema_id)
            }
            SchemaNotConfigured { schema_id } => {
                write!(f, "Schema '{}' not configured for query", schema_id)
            }
            NoMetricsOrDrilldown => {
                write!(f, "Query must contain at least 1 metric or 1 drilldown")
            }
            MetricFieldNotFound {
                metric_name,
                field_name,
                source_kind,
            } => write!(
                f,
                r#""{}" metric field "{}" not found in {}"#,
                metric_name, field_name, source_kind
            ),
            MetricFieldInvalidDataType {
                metric_name,
                field_name,
                expected,
                got,
            } => {
                write!(
                    f,
                    r#""{}" metric field "{}" is type {}; must be "#,
                    metric_name, field_name, got
                )?;

                // add the list of expected data types in the form:
                // number, bool or timestamp

                // add first data type without a comma
                if let Some(dt) = expected.get(0) {
                    write!(f, "{}", dt)?;
                }

                // add all expected types except last separated by comma
                if let Some(dts) = expected.get(1..expected.len() - 1) {
                    for dt in dts {
                        write!(f, ", {}", dt)?;
                    }
                }

                // add "or <last type>"
                if expected.len() > 1 {
                    if let Some(dt) = expected.last() {
                        write!(f, " or {}", dt)?;
                    }
                }

                Ok(())
            }
            MetricNoFields { metric_name } => {
                write!(f, r#""{}" metric must have at least 1 field"#, metric_name)
            }
            MetricOpNotImplemented {
                metric_name,
                op_name,
            } => write!(
                f,
                r#""{}" metric operation "{}" is not yet supported"#,
                metric_name, op_name
            ),
            QuantileOutsideRange {
                metric_name,
                fraction,
            } => write!(
                f,
                r#""{}" quantile metric fraction must be between 0 and 1, inclusive; got {}"#,
                metric_name, fraction
            ),
            DrilldownFieldNotFound {
                drilldown_name,
                field_name,
                source_kind,
            } => write!(
                f,
                r#""{}" drilldown field "{}" not found in {}"#,
                drilldown_name, field_name, source_kind
            ),
            DuplicateColumnName { name } => write!(
                f,
                r#"Metric and drilldown names must be unique. "{}" used more than once"#,
                name
            ),
            FilterCombinatorField {
                filter_kind,
                field_name,
            } => write!(
                f,
                r#"Filter combinator "{}" cannot have fields. Found field "{}""#,
                filter_kind, field_name
            ),
            FilterCombinatorSize { filter_kind } => write!(
                f,
                r#"Filter combinator "{}" must contain at least 2 filters"#,
                filter_kind
            ),
            FilterMissingField { filter_kind } => {
                write!(f, r#""{}" filters must have a field"#, filter_kind)
            }
            FilterFieldNotFound {
                filter_kind,
                field_name,
                source_kind,
            } => write!(
                f,
                r#""{}" filter field "{}" not found in {}"#,
                filter_kind, field_name, source_kind
            ),
            FilterFieldInvalidDataType {
                filter_kind,
                field_name,
                expected,
                got,
            } => write!(
                f,
                r#"the '{}' filter requires fields of type {}; field '{}' is of type {}"#,
                filter_kind,
                expected
                    .into_iter()
                    .map(|dt| dt.to_string())
                    .collect::<Vec<String>>()
                    .join(", "),
                field_name,
                got,
            ),
            FilterValueInvalidDataType {
                filter_kind,
                field_name,
                expected,
                source_kind,
            } => write!(
                f,
                r#""{}" filter applied to "{}" field from {} has value with unexpected data type. Expected: {}"#,
                filter_kind, field_name, source_kind, expected
            ),
            FilterInvalidTimestampValue {
                filter_kind,
                field_name,
                value,
                err,
                source_kind,
            } => write!(
                f,
                r#""{}" filter applied to "{}" field from {} has an invalid timestamp value: {}. Reason: {}"#,
                filter_kind, field_name, source_kind, value, err
            ),
            FilterInEmpty => write!(f, r#""in" filter must have at least 1 value"#),
            ColumnNotFound { name } => write!(
                f,
                r#"Ordered column "{}" not found in query drilldown or metrics"#,
                name
            ),
            DuplicateOrderedColumn { name } => {
                write!(f, r#""{}" mentioned more than once in column order"#, name)
            }
            SortFieldNotFound { name } => {
                write!(
                    f,
                    r#"Sort field "{}" not found in query columns (metrics/drilldown)"#,
                    name
                )
            }
            DuplicateSortField { name } => {
                write!(f, r#"Field "{}" found more than once in sort list"#, name)
            }
            SubqueryTotals => write!(
                f,
                r#"Totals can only be used in the main query (not "source" subqueries)"#
            ),
            ZeroLimit => write!(f, "Limit must be greater than 0"),
        }
    }
}

impl Error for ValidationError {}
