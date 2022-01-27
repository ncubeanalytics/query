use lib::query::Query;
use lib::schema::Schema;
use lib::validate::validate_filters;

pub mod error;

use error::{ValidationError, ValidationListResult};

const DEFAULT_ERRS_CAP: usize = 3;

/// Validate a query used for subscriptions.
/// Only filters are allowed, all the other fields must be empty.
pub fn validate_query(query: &Query, schema: &Schema) -> ValidationListResult<()> {
    let mut errs = Vec::with_capacity(DEFAULT_ERRS_CAP);

    // all fields except filters should be empty
    if !query.metrics.is_empty() {
        errs.push(ValidationError::MetricsPresent);
    }

    if !query.drilldown.is_empty() {
        errs.push(ValidationError::DrilldownPresent);
    }

    if query.source.is_some() {
        errs.push(ValidationError::SourcePresent);
    }

    if !query.sort.is_empty() {
        errs.push(ValidationError::SortPresent);
    }

    if !query.columns.is_empty() {
        errs.push(ValidationError::ColumnsPresent);
    }

    if query.limit.is_some() {
        errs.push(ValidationError::LimitPresent);
    }

    if query.totals {
        errs.push(ValidationError::TotalsPresent);
    }

    // filters, if any, must be valid
    if query.filters.is_empty() {
        return ok_or_errs(errs);
    }

    let fields = schema.into();

    errs.append(
        &mut validate_filters(&query.filters, &fields)
            .into_iter()
            .map(ValidationError::from)
            .collect(),
    );

    ok_or_errs(errs)
}

fn ok_or_errs(errs: Vec<ValidationError>) -> ValidationListResult<()> {
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs)
    }
}

#[cfg(test)]
mod test {
    use super::*;

    use lib::query::{Direction, Drilldown, Filter, FilterKind, Metric, MetricOp, Nulls, Sort};
    use lib::schema::{DataType, Schema};
    use lib::test_util::*;
    use lib::validate::error::ValidationError as LibValidationError;

    #[test]
    fn test_validate_query() {
        let cases = vec![
            (
                Query {
                    metrics: vec![],
                    drilldown: vec![],
                    source: None,
                    sort: vec![],
                    columns: vec![],
                    limit: None,
                    totals: false,
                    filters: vec![],
                },
                schema_1(),
                Ok(()),
            ),
            (
                Query {
                    metrics: vec![],
                    drilldown: vec![],
                    source: None,
                    sort: vec![],
                    columns: vec![],
                    limit: None,
                    totals: false,
                    filters: vec![Filter {
                        field: Some("filter_field".to_string()),
                        kind: FilterKind::Lt(1.into()),
                        negate: false,
                    }],
                },
                Schema::with_fields(&[("filter_field", DataType::Number)]),
                Ok(()),
            ),
            (
                Query {
                    metrics: vec![Metric::with_op(MetricOp::row_count())],
                    drilldown: vec![Drilldown::with_field("drilldown_test")],
                    source: Some(Box::new(Query::with_metric_ops(
                        vec![MetricOp::row_count()],
                    ))),
                    sort: vec![Sort {
                        field: "sort_test".to_string(),
                        direction: Direction::default(),
                        nulls: Nulls::default(),
                    }],
                    columns: vec!["columns_test".to_string()],
                    limit: Some(4),
                    totals: true,
                    filters: vec![Filter {
                        field: None,
                        kind: FilterKind::Lt(1.into()),
                        negate: false,
                    }],
                },
                schema_1(),
                Err(vec![
                    ValidationError::MetricsPresent,
                    ValidationError::DrilldownPresent,
                    ValidationError::SourcePresent,
                    ValidationError::SortPresent,
                    ValidationError::ColumnsPresent,
                    ValidationError::LimitPresent,
                    ValidationError::TotalsPresent,
                    ValidationError::Lib(LibValidationError::filter_missing_field("lt")),
                ]),
            ),
        ];

        for (query, schema, result) in cases.into_iter() {
            let validation_result = validate_query(&query, &schema);

            match result {
                Ok(()) => assert!(validation_result.is_ok()),
                Err(errs) => {
                    let validation_errs = validation_result.unwrap_err();

                    assert_eq!(validation_errs.len(), errs.len());

                    for err in errs.iter() {
                        assert!(validation_errs.contains(err));
                    }
                }
            }
        }
    }
}
