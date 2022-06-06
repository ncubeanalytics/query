//! Query validation rules:
//!
//! all columns (metrics + drilldown):
//! * must have unique names
//! * all names in `query.columns` must be defined as metrics or drilldown
//! * `query.columns` must have no duplicates
//! * column order is only considered in the top level query
//!
//! metrics:
//! * query must have at least 1 metric
//! * all metric fields must exist in source (subquery or schema)
//! * each metric must be applied to fields with supported data types
//! * metrics with field lists (sum, count distinct) must have at least 1 field
//! * quantile fraction must be between 0 and 1
//! * filters must be valid, same as the query filters
//!
//! drilldown:
//! * fields must exist in source (subquery/schema)
//!
//! filters:
//! * combinator filters (AND/OR) must not have a field
//! * combinator filters must contain at least 2 filters
//! * IN filter has at least 1 value
//! * all other filters must have a field
//! * filter fields must exist
//! * filter values must be the same data types as their fields
//! * filters applied to timestamp fields must be valid timestamps?
//!
//! sort:
//! * fields must exist in current query (not source)
//! * fields must not repeat in sort list
//!
//! totals:
//! * must only be defined in the main, top-level query and not subqueries
//!
//! limit:
//! * must be > 0

use std::collections::{HashMap, HashSet};
use std::fmt;

use chrono::DateTime;
use serde::Serialize;

use crate::query::{Filter, FilterKind, FilterValue, MetricOp, Query, Sort};
use crate::schema::{DataType, Schema};

pub mod error;

use error::{ValidationError, ValidationListResult, ValidationResult};

/// Default query nested sources capacity.
const DEF_SOURCE_CAP: usize = 16;
/// Default query validation error capacity.
const DEF_ERR_CAP: usize = 8;

/// Minimum subfilters that a filter combinator must contain.
const MIN_COMBINATOR_FILTERS: usize = 2;

/// A map of field names to field data types.
pub type Fields = HashMap<String, DataType>;

/// Contains a (sub)query and the source fields available to it.
#[derive(Debug)]
pub struct ExtendedQuery {
    pub query: Query,
    pub source_fields: Fields,
}

impl ExtendedQuery {
    fn new(query: Query, source_fields: SourceFields) -> ExtendedQuery {
        ExtendedQuery {
            query,
            source_fields: source_fields.fields,
        }
    }
}

/// Contains a list of subqueries created from a full query.
/// Starts with the innermost subquery and the fields available to it (from
/// schema) followed by its parent and the fields available to it (from the
/// previous subquery), its parent and so on up to and including the main,
/// top-level query.
#[derive(Debug)]
pub struct ExtendedQueries {
    pub queries: Vec<ExtendedQuery>,
}

/// A list of field names and their data types available for a query to use.
/// Can either be built from a schema or a combination of metrics and drilldowns
/// of a subquery.
#[derive(Debug)]
pub struct SourceFields {
    pub fields: Fields,
    pub kind: SourceKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Schema { id: i32 },
    Subquery,
}

impl<'q> fmt::Display for SourceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceKind::Schema { id } => write!(f, "schema {}", id),
            SourceKind::Subquery => write!(f, "subquery"),
        }
    }
}

impl From<&Schema> for SourceFields {
    fn from(schema: &Schema) -> SourceFields {
        let fields = match schema.latest_rev() {
            Some(rev) => rev
                .fields
                .iter()
                .map(|(name, field)| (name.clone(), field.data_type))
                .collect(),

            None => HashMap::new(),
        };

        SourceFields {
            fields,
            kind: SourceKind::Schema { id: schema.id },
        }
    }
}

/// Validates and extends a given query.
pub fn validate_extend(
    mut main_query: Query,
    schema: &Schema,
) -> ValidationListResult<ExtendedQueries> {
    // make a list of subqueries (excluding main query), innermost last
    let mut subqueries = Vec::with_capacity(DEF_SOURCE_CAP);

    let mut source = main_query.source.take();

    while let Some(mut subquery) = source {
        source = subquery.source.take();

        subqueries.push(*subquery);
    }

    // make a list of extended queries starting with innermost and ending with
    // main query

    let mut extended_queries = ExtendedQueries {
        // +1 for main query
        queries: Vec::with_capacity(subqueries.len() + 1),
    };

    // innermost subquery is validated against schema
    let mut source_fields = SourceFields::from(schema);

    // validate and extend each subquery
    for subquery in subqueries.into_iter().rev() {
        // if a subquery is invalid it makes no sense to validate its ancestors,
        // so return the errors immediately
        let exposed_fields = validate_subquery(&subquery, &source_fields)?;

        // add subquery to extended list
        extended_queries
            .queries
            .push(ExtendedQuery::new(subquery, source_fields));

        source_fields = exposed_fields;
    }

    // validate main query
    validate_query(&main_query, &source_fields, true)?;

    // add it to extended list
    extended_queries
        .queries
        .push(ExtendedQuery::new(main_query, source_fields));

    Ok(extended_queries)
}

/// Validates a subquery.
///
/// Besides common validation, subqueries cannot have "totals".
///
/// Returns the fields exposed by the given subquery.
fn validate_subquery(
    subquery: &Query,
    source_fields: &SourceFields,
) -> ValidationListResult<SourceFields> {
    let totals_err = if subquery.totals {
        Some(ValidationError::SubqueryTotals)
    } else {
        None
    };

    let validation = validate_query(subquery, source_fields, false);

    match (validation, totals_err) {
        (v, None) => v,
        (Ok(_), Some(e)) => Err(vec![e]),
        (Err(mut errs), Some(e)) => {
            errs.push(e);
            Err(errs)
        }
    }
}

/// Common validation for queries (main and subqueries).
/// Returns the query's exposed fields.
fn validate_query(
    query: &Query,
    source_fields: &SourceFields,
    with_column_order: bool,
) -> ValidationListResult<SourceFields> {
    let (exposed, mut errs) = validate_columns(query, source_fields, with_column_order);

    errs.append(&mut validate_filters(&query.filters, source_fields));

    errs.append(&mut validate_sort(&query.sort, &exposed));

    if query.limit == Some(0) {
        errs.push(ValidationError::ZeroLimit);
    }

    if errs.is_empty() {
        Ok(exposed)
    } else {
        Err(errs)
    }
}

/// Validate drilldown and metrics.
/// If `with_order` is true also validates `query.columns`.
fn validate_columns(
    query: &Query,
    source_fields: &SourceFields,
    with_order: bool,
) -> (SourceFields, Vec<ValidationError>) {
    // rules:
    // * metrics and drilldowns, combined, must have unique names
    // * all names in `query.columns` must be defined as metrics or drilldown
    // * `query.columns` must have no duplicates

    let mut exposed = SourceFields {
        fields: HashMap::with_capacity(query.metrics.len() + query.drilldown.len()),
        kind: SourceKind::Subquery,
    };

    // must have at least 1 metric or drilldown
    if query.metrics.is_empty() && query.drilldown.is_empty() {
        return (exposed, vec![ValidationError::NoMetricsOrDrilldown]);
    }

    let mut errs = validate_metrics(query, source_fields, &mut exposed);

    // because drilldown validation is simple and it's easier to add exposed
    // drilldown fields directly, we validate drilldown here instead of a
    // separate fn

    // drilldown rules:
    // * fields must exist in source (subquery/schema)
    for drilldown in query.drilldown.iter() {
        let drilldown_name = drilldown.final_name();

        if let Some(data_type) = source_fields.fields.get(drilldown.field.as_str()) {
            // if insert returns some, it means another column with the same
            // name was already present
            if exposed
                .fields
                // drilldown data types are the same as their fields
                .insert(drilldown_name.to_owned(), *data_type)
                .is_some()
            {
                errs.push(ValidationError::duplicate_column(drilldown_name))
            }
        } else {
            errs.push(ValidationError::drilldown_field_not_found(
                drilldown_name,
                &drilldown.field,
                source_fields.kind,
            ));
        }
    }

    if with_order {
        let mut columns = HashSet::with_capacity(query.columns.len());

        for column in query.columns.iter() {
            // must be a metric or drilldown
            if !exposed.fields.contains_key(column.as_str()) {
                errs.push(ValidationError::column_not_found(column));
                continue;
            }

            // must be unique in the `query.columns` list
            // insert returns false when item already exists in set
            if !columns.insert(column) {
                errs.push(ValidationError::duplicate_ordered_column(column));
            }
        }
    }

    (exposed, errs)
}

/// Returns the list of available metric fields that this (sub)query exposes and
/// the found validation errors.
fn validate_metrics(
    query: &Query,
    source_fields: &SourceFields,
    exposed: &mut SourceFields,
) -> Vec<ValidationError> {
    // rules:
    // * query must have at least 1 metric
    // * all metric fields must exist in source (source_fields)
    // * each metric must be applied to fields with supported data types
    // * metrics with field lists (sum, count distinct) must have at least 1 field
    // * quantile fraction must be between 0 and 1
    // * filters must be valid, just like the query filters

    let mut errs = Vec::with_capacity(DEF_ERR_CAP);

    for metric in query.metrics.iter() {
        let metric_name = metric.final_name();

        let return_data_type = match &metric.op {
            MetricOp::Sum { fields } => {
                if fields.is_empty() {
                    errs.push(ValidationError::metric_no_fields(metric_name.as_ref()));
                    continue;
                }

                for field in fields.iter() {
                    errs.extend(validate_number_field_metric(
                        source_fields,
                        &metric_name,
                        field,
                    ));
                }

                DataType::Number
            }

            MetricOp::Max { field } | MetricOp::Min { field } => {
                match source_fields.fields.get(field.as_str()) {
                    Some(dt) => *dt,
                    None => {
                        errs.push(ValidationError::metric_field_not_found(
                            metric_name.as_ref(),
                            field,
                            source_fields.kind,
                        ));
                        continue;
                    }
                }
            }

            MetricOp::Count { distinct_on, .. } => {
                // all fields must exist in source
                for field in distinct_on.iter() {
                    if !source_fields.fields.contains_key(field.as_str()) {
                        errs.push(ValidationError::metric_field_not_found(
                            metric_name.as_ref(),
                            field,
                            source_fields.kind,
                        ));
                    }
                }

                DataType::Number
            }

            MetricOp::Avg { field } => {
                errs.extend(validate_number_field_metric(
                    source_fields,
                    &metric_name,
                    field,
                ));

                DataType::Number
            }

            MetricOp::Quantile { field, fraction } => {
                // fraction must be in [0.0, 1.0]
                if *fraction < 0.0 || *fraction > 1.0 {
                    errs.push(ValidationError::quantile_range(
                        metric_name.as_ref(),
                        *fraction,
                    ))
                }

                match source_fields.fields.get(field.as_str()) {
                    Some(dt @ DataType::Number) | Some(dt @ DataType::Timestamp) => *dt,
                    Some(dt) => {
                        errs.push(ValidationError::metric_field_invalid_type(
                            metric_name.as_ref(),
                            field,
                            vec![DataType::Number, DataType::Timestamp],
                            *dt,
                        ));
                        continue;
                    }
                    None => {
                        errs.push(ValidationError::metric_field_not_found(
                            metric_name.as_ref(),
                            field,
                            source_fields.kind,
                        ));
                        continue;
                    }
                }
            }

            MetricOp::First { .. }
            | MetricOp::Last { .. }
            | MetricOp::Nth { .. }
            | MetricOp::ArrayAgg { .. }
            | MetricOp::StringAgg { .. } => {
                errs.push(ValidationError::metric_op_not_implemented(
                    metric_name.as_ref(),
                    metric.op.name(),
                ));
                continue;
            }
        };

        // metric filters must be valid
        errs.append(&mut validate_filters(&metric.filters, source_fields));

        // if insert returns Some it means that the key was already present,
        // which means that 2 metrics have the same name
        if exposed
            .fields
            .insert(metric_name.clone().into_owned(), return_data_type)
            .is_some()
        {
            errs.push(ValidationError::duplicate_column(metric_name.as_ref()))
        }
    }

    errs
}

/// Validate a number metric field.
/// * must be of DataType::Number
/// * must exist in the list of source fields
///
/// Pushes errors to the given error list.
fn validate_number_field_metric(
    source_fields: &SourceFields,
    metric_name: &str,
    field_name: &str,
) -> Option<ValidationError> {
    match source_fields.fields.get(field_name) {
        // field data type must be Number
        Some(DataType::Number) => None,
        Some(dt) => Some(ValidationError::metric_field_invalid_type(
            metric_name,
            field_name,
            vec![DataType::Number],
            *dt,
        )),
        // field must be available in source
        None => Some(ValidationError::metric_field_not_found(
            metric_name,
            field_name,
            source_fields.kind,
        )),
    }
}

pub fn validate_filters(filters: &[Filter], source_fields: &SourceFields) -> Vec<ValidationError> {
    // rules:
    // * combinator filters (AND/OR) must not have a field
    // * combinator filters must contain at least 2 filters
    // * all other filters must have a field
    // * IN filter has at least 1 value
    // * filter fields must exist
    // * filter values must be the same data types as their fields
    // * filters applied to timestamp fields must be valid timestamps
    // * filter number values may also be sent as strings
    if filters.is_empty() {
        return Vec::new();
    }

    let mut errs = Vec::with_capacity(DEF_ERR_CAP);

    for filter in filters.iter() {
        match &filter.kind {
            FilterKind::And(subfilters) | FilterKind::Or(subfilters) => {
                // must not have a field
                if let Some(field) = &filter.field {
                    errs.push(ValidationError::filter_combinator_field(
                        filter.kind.as_str(),
                        field,
                    ));
                }

                // must have the minimum amount of subfilters
                if subfilters.len() < MIN_COMBINATOR_FILTERS {
                    errs.push(ValidationError::filter_combinator_size(
                        filter.kind.as_str(),
                    ));
                }

                // subfilters must be valid as well
                errs.append(&mut validate_filters(subfilters, source_fields));
            }

            FilterKind::Equal(value)
            | FilterKind::Lt(value)
            | FilterKind::Lte(value)
            | FilterKind::Gt(value)
            | FilterKind::Gte(value) => match validate_filter_field(filter, source_fields) {
                Ok((field, data_type)) => errs.extend(validate_filter_value(
                    field,
                    value,
                    &filter.kind,
                    data_type,
                    source_fields.kind,
                )),
                Err(err) => errs.push(err),
            },

            FilterKind::In(values) => {
                // must have at least 1 value
                if values.is_empty() {
                    errs.push(ValidationError::FilterInEmpty);
                }

                match validate_filter_field(filter, source_fields) {
                    Ok((field, data_type)) => {
                        for value in values {
                            errs.extend(validate_filter_value(
                                field,
                                value,
                                &filter.kind,
                                data_type,
                                source_fields.kind,
                            ));
                        }
                    }
                    Err(err) => errs.push(err),
                }
            }

            FilterKind::Range(values) => match validate_filter_field(filter, source_fields) {
                Ok((field, data_type)) => {
                    for value in values {
                        errs.extend(validate_filter_value(
                            field,
                            value,
                            &filter.kind,
                            data_type,
                            source_fields.kind,
                        ));
                    }
                }
                Err(err) => errs.push(err),
            },
            FilterKind::StartsWith(_) | FilterKind::Contains(_) => {
                match validate_filter_field(filter, source_fields) {
                    Err(err) => errs.push(err),
                    _ => {}
                }
            }
        }
    }

    errs
}

/// Validates that the filter has a field and it is available in the source.
/// For filters that have specific field type requirements, validates that the requested field
/// is of the right type.
/// If found, returns the field and its data type.
fn validate_filter_field<'f>(
    filter: &'f Filter,
    source_fields: &SourceFields,
) -> ValidationResult<(&'f str, DataType)> {
    // filter must have field
    if let Some(field) = &filter.field {
        // field must be available in source
        match source_fields.fields.get(field.as_str()) {
            Some(data_type) => {
                match filter.kind {
                    FilterKind::StartsWith(_) | FilterKind::Contains(_) => {
                        if *data_type != DataType::Text {
                            return Err(ValidationError::filter_field_invalid_type(
                                filter.kind.as_str(),
                                field.as_ref(),
                                vec![DataType::Text],
                                *data_type,
                            ));
                        }
                    }
                    _ => {}
                };
                Ok((field, *data_type))
            }
            None => Err(ValidationError::filter_field_not_found(
                filter.kind.as_str(),
                field.as_ref(),
                source_fields.kind,
            )),
        }
    } else {
        Err(ValidationError::filter_missing_field(filter.kind.as_str()))
    }
}

fn validate_filter_value(
    field: &str,
    value: &FilterValue,
    kind: &FilterKind,
    data_type: DataType,
    source_kind: SourceKind,
) -> Option<ValidationError> {
    // null values match any data type
    if !value.is_null() {
        match (value, data_type) {
            // valid combinations
            (FilterValue::Number(_), DataType::Number)
            | (FilterValue::Boolean(_), DataType::Boolean)
            | (FilterValue::Text(_), DataType::Text) => {}

            // numbers can also be sent as strings
            (FilterValue::Text(s), DataType::Number) => {
                if s.parse::<f64>().is_err() {
                    return Some(ValidationError::filter_value_type(
                        kind.as_str(),
                        field,
                        data_type,
                        source_kind,
                    ));
                }
            }

            // timestamp strings must be valid timestamps
            (FilterValue::Text(s), DataType::Timestamp) => {
                if let Err(err) = DateTime::parse_from_rfc3339(s) {
                    return Some(ValidationError::filter_invalid_timestamp(
                        kind.as_str(),
                        field,
                        s,
                        err,
                        source_kind,
                    ));
                }
            }

            // anything else is invalid
            _ => {
                return Some(ValidationError::filter_value_type(
                    kind.as_str(),
                    field,
                    data_type,
                    source_kind,
                ));
            }
        }
    }

    None
}

/// Validates the query sort list.
/// `exposed` is the list of available fields of the current query.
fn validate_sort(sort_list: &[Sort], exposed: &SourceFields) -> Vec<ValidationError> {
    let mut errs = Vec::with_capacity(DEF_ERR_CAP);
    let mut fields = HashSet::with_capacity(sort_list.len());

    for sort in sort_list.iter() {
        // all sort fields must be part of the current query
        if !exposed.fields.contains_key(sort.field.as_str()) {
            errs.push(ValidationError::sort_not_found(&sort.field));
            continue;
        }

        // fields must not repeat in sort list
        if !fields.insert(&sort.field) {
            errs.push(ValidationError::duplicate_sort(&sort.field));
        }
    }

    errs
}

#[cfg(test)]
mod test {
    use super::*;

    use crate::query::{Direction, Drilldown, Metric, Nulls};
    use crate::test_util::*;

    #[test]
    fn test_filter_field_invalid_type() {
        let query = Query {
            metrics: vec![],
            drilldown: vec![Drilldown::with_field("number_field")],
            filters: vec![Filter {
                field: Some("number_field".to_string()),
                kind: FilterKind::StartsWith("a".to_owned()),
                negate: false,
            }],
            source: None,
            sort: vec![],
            columns: vec![],
            limit: None,
            totals: false,
        };
        let schema = Schema::with_fields(&[("number_field", DataType::Number)]);

        let validation_errs =
            validate_extend(query, &schema).expect_err("invalid query passed validation");

        assert_eq!(
            validation_errs,
            vec![ValidationError::filter_field_invalid_type(
                "startswith",
                "number_field",
                vec![DataType::Text],
                DataType::Number
            )]
        );
    }

    #[test]
    fn test_invalid_query() {
        use ValidationError::*;

        let source_kind = SourceKind::Schema { id: 1 };

        let cases = vec![
            // totals in subquery
            (
                Query {
                    source: Some(Box::new(Query {
                        totals: true,
                        ..Query::with_metric_ops(vec![MetricOp::Avg {
                            field: "test".to_string(),
                        }])
                    })),
                    ..Query::with_metric_ops(vec![MetricOp::Avg {
                        field: "test".to_string(),
                    }])
                },
                Schema::with_fields(&[("test", DataType::Number)]),
                vec![SubqueryTotals],
            ),
            // no metrics
            (
                Query::with_metrics(vec![]),
                schema_1(),
                vec![NoMetricsOrDrilldown],
            ),
            // all other errors
            (
                Query {
                    metrics: vec![
                        Metric {
                            name: Some("field_not_found".to_string()),
                            op: MetricOp::Avg {
                                field: "not_in_schema".to_string(),
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("invalid_sum_type".to_string()),
                            op: MetricOp::Sum {
                                fields: vec![
                                    "text_field".to_string(),
                                    "bool_field".to_string(),
                                    "timestamp_field".to_string(),
                                ],
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("invalid_avg_type".to_string()),
                            op: MetricOp::Avg {
                                field: "bool_field".to_string(),
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("invalid_quantile_bool_type".to_string()),
                            op: MetricOp::Quantile {
                                field: "bool_field".to_string(),
                                fraction: 0.2,
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("invalid_quantile_text_type".to_string()),
                            op: MetricOp::Quantile {
                                field: "text_field".to_string(),
                                fraction: 0.2,
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("sum_no_fields".to_string()),
                            op: MetricOp::Sum { fields: vec![] },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("first_not_impl".to_string()),
                            op: MetricOp::First {
                                field: "test".to_string(),
                                sort: vec![],
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("last_not_impl".to_string()),
                            op: MetricOp::Last {
                                field: "test".to_string(),
                                sort: vec![],
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("nth_not_impl".to_string()),
                            op: MetricOp::Nth {
                                field: "test".to_string(),
                                sort: vec![],
                                position: 1,
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("array_agg_not_impl".to_string()),
                            op: MetricOp::ArrayAgg {
                                field: "test".to_string(),
                                sort: vec![],
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("string_agg_not_impl".to_string()),
                            op: MetricOp::StringAgg {
                                field: "test".to_string(),
                                sort: vec![],
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("quantile_lt_range".to_string()),
                            op: MetricOp::Quantile {
                                field: "number_field".to_string(),
                                fraction: -0.1,
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("quantile_gt_range".to_string()),
                            op: MetricOp::Quantile {
                                field: "number_field".to_string(),
                                fraction: 1.1,
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("metric_with_metric_duplicate".to_string()),
                            op: MetricOp::row_count(),
                            filters: vec![],
                        },
                        Metric {
                            name: Some("metric_with_metric_duplicate".to_string()),
                            op: MetricOp::row_count(),
                            filters: vec![],
                        },
                        Metric {
                            name: Some("metric_with_drilldown_duplicate".to_string()),
                            op: MetricOp::row_count(),
                            filters: vec![],
                        },
                        Metric {
                            name: Some("with_filter_errors".to_string()),
                            op: MetricOp::row_count(),
                            filters: vec![Filter {
                                field: Some("metric_filter_field_not_found".to_string()),
                                kind: FilterKind::Equal(1.into()),
                                negate: false,
                            }],
                        },
                        Metric {
                            name: Some("valid_for_duplicate_sort".to_string()),
                            op: MetricOp::row_count(),
                            filters: vec![],
                        },
                    ],
                    drilldown: vec![
                        Drilldown {
                            name: Some("field_not_found".to_string()),
                            field: "not_in_schema".to_string(),
                        },
                        Drilldown {
                            name: Some("metric_with_drilldown_duplicate".to_string()),
                            field: "text_field".to_string(),
                        },
                        Drilldown {
                            name: Some("drilldown_with_drilldown_duplicate".to_string()),
                            field: "bool_field".to_string(),
                        },
                        Drilldown {
                            name: Some("drilldown_with_drilldown_duplicate".to_string()),
                            field: "number_field".to_string(),
                        },
                        Drilldown {
                            name: Some("valid_for_duplicate_column".to_string()),
                            field: "timestamp_field".to_string(),
                        },
                    ],
                    filters: vec![
                        Filter {
                            field: Some("and_with_field".to_string()),
                            kind: FilterKind::And(vec![]),
                            negate: false,
                        },
                        Filter {
                            field: Some("or_with_field".to_string()),
                            kind: FilterKind::Or(vec![Filter {
                                field: Some("number_field".to_string()),
                                kind: FilterKind::Equal(1.into()),
                                negate: false,
                            }]),
                            negate: true,
                        },
                        Filter {
                            field: None,
                            kind: FilterKind::Equal(1.into()),
                            negate: false,
                        },
                        Filter {
                            field: None,
                            kind: FilterKind::In(vec![]),
                            negate: false,
                        },
                        Filter {
                            field: None,
                            kind: FilterKind::Lt(1.into()),
                            negate: false,
                        },
                        Filter {
                            field: None,
                            kind: FilterKind::Lte(1.into()),
                            negate: false,
                        },
                        Filter {
                            field: None,
                            kind: FilterKind::Gt(1.into()),
                            negate: false,
                        },
                        Filter {
                            field: None,
                            kind: FilterKind::Gte(1.into()),
                            negate: false,
                        },
                        Filter {
                            field: None,
                            kind: FilterKind::Range([1.into(), 2.into()]),
                            negate: true,
                        },
                        Filter {
                            field: Some("not_in_schema".to_string()),
                            kind: FilterKind::Lt(1.into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("text_field".to_string()),
                            kind: FilterKind::Equal(1.into()),
                            negate: true,
                        },
                        Filter {
                            field: Some("bool_field".to_string()),
                            kind: FilterKind::Lt(1.into()),
                            negate: true,
                        },
                        Filter {
                            field: Some("number_field".to_string()),
                            kind: FilterKind::Lte(true.into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("number_field".to_string()),
                            kind: FilterKind::Gte("2000a".into()),
                            negate: true,
                        },
                        Filter {
                            field: Some("timestamp_field".to_string()),
                            kind: FilterKind::Gt(1.into()),
                            negate: true,
                        },
                        Filter {
                            field: Some("number_field".to_string()),
                            kind: FilterKind::StartsWith("a".to_owned()),
                            negate: false,
                        },
                        Filter {
                            field: Some("bool_field".to_string()),
                            kind: FilterKind::Contains("ba".to_owned()),
                            negate: false,
                        },
                        Filter {
                            field: Some("timestamp_field".to_string()),
                            kind: FilterKind::Gte("invalid_timestamp".into()),
                            negate: true,
                        },
                    ],
                    columns: vec![
                        "not_in_drilldown_or_metrics".to_string(),
                        "valid_for_duplicate_column".to_string(),
                        "valid_for_duplicate_column".to_string(),
                    ],
                    sort: vec![
                        Sort {
                            field: "not_in_schema".to_string(),
                            direction: Direction::Asc,
                            nulls: Nulls::Last,
                        },
                        Sort {
                            field: "valid_for_duplicate_sort".to_string(),
                            direction: Direction::Asc,
                            nulls: Nulls::Last,
                        },
                        Sort {
                            field: "valid_for_duplicate_sort".to_string(),
                            direction: Direction::Asc,
                            nulls: Nulls::Last,
                        },
                    ],
                    limit: Some(0),
                    totals: false,
                    source: None,
                },
                Schema::with_fields(&[
                    ("text_field", DataType::Text),
                    ("bool_field", DataType::Boolean),
                    ("number_field", DataType::Number),
                    ("timestamp_field", DataType::Timestamp),
                ]),
                vec![
                    ValidationError::metric_field_not_found(
                        "field_not_found",
                        "not_in_schema",
                        SourceKind::Schema { id: 1 },
                    ),
                    ValidationError::metric_field_invalid_type(
                        "invalid_sum_type",
                        "text_field",
                        vec![DataType::Number],
                        DataType::Text,
                    ),
                    ValidationError::metric_field_invalid_type(
                        "invalid_sum_type",
                        "bool_field",
                        vec![DataType::Number],
                        DataType::Boolean,
                    ),
                    ValidationError::metric_field_invalid_type(
                        "invalid_sum_type",
                        "timestamp_field",
                        vec![DataType::Number],
                        DataType::Timestamp,
                    ),
                    ValidationError::metric_field_invalid_type(
                        "invalid_avg_type",
                        "bool_field",
                        vec![DataType::Number],
                        DataType::Boolean,
                    ),
                    ValidationError::metric_field_invalid_type(
                        "invalid_quantile_bool_type",
                        "bool_field",
                        vec![DataType::Number, DataType::Timestamp],
                        DataType::Boolean,
                    ),
                    ValidationError::metric_field_invalid_type(
                        "invalid_quantile_text_type",
                        "text_field",
                        vec![DataType::Number, DataType::Timestamp],
                        DataType::Text,
                    ),
                    ValidationError::metric_no_fields("sum_no_fields"),
                    ValidationError::metric_op_not_implemented("first_not_impl", "first"),
                    ValidationError::metric_op_not_implemented("last_not_impl", "last"),
                    ValidationError::metric_op_not_implemented("nth_not_impl", "nth"),
                    ValidationError::metric_op_not_implemented("array_agg_not_impl", "array_agg"),
                    ValidationError::metric_op_not_implemented("string_agg_not_impl", "string_agg"),
                    ValidationError::quantile_range("quantile_lt_range", -0.1),
                    ValidationError::quantile_range("quantile_gt_range", 1.1),
                    ValidationError::duplicate_column("metric_with_metric_duplicate"),
                    ValidationError::filter_field_not_found(
                        "equal",
                        "metric_filter_field_not_found",
                        source_kind,
                    ),
                    ValidationError::drilldown_field_not_found(
                        "field_not_found",
                        "not_in_schema",
                        source_kind,
                    ),
                    ValidationError::duplicate_column("metric_with_drilldown_duplicate"),
                    ValidationError::duplicate_column("drilldown_with_drilldown_duplicate"),
                    ValidationError::filter_combinator_field("and", "and_with_field"),
                    ValidationError::filter_combinator_size("and"),
                    ValidationError::filter_combinator_field("or", "or_with_field"),
                    ValidationError::filter_combinator_size("or"),
                    ValidationError::filter_missing_field("equal"),
                    ValidationError::filter_missing_field("in"),
                    ValidationError::FilterInEmpty,
                    ValidationError::filter_missing_field("lt"),
                    ValidationError::filter_missing_field("lte"),
                    ValidationError::filter_missing_field("gt"),
                    ValidationError::filter_missing_field("gte"),
                    ValidationError::filter_missing_field("range"),
                    ValidationError::filter_field_not_found("lt", "not_in_schema", source_kind),
                    ValidationError::filter_value_type(
                        "equal",
                        "text_field",
                        DataType::Text,
                        source_kind,
                    ),
                    ValidationError::filter_value_type(
                        "lt",
                        "bool_field",
                        DataType::Boolean,
                        source_kind,
                    ),
                    ValidationError::filter_value_type(
                        "lte",
                        "number_field",
                        DataType::Number,
                        source_kind,
                    ),
                    ValidationError::filter_value_type(
                        "gte",
                        "number_field",
                        DataType::Number,
                        source_kind,
                    ),
                    ValidationError::filter_value_type(
                        "gt",
                        "timestamp_field",
                        DataType::Timestamp,
                        source_kind,
                    ),
                    ValidationError::filter_field_invalid_type(
                        "startswith",
                        "number_field",
                        vec![DataType::Text],
                        DataType::Number,
                    ),
                    ValidationError::filter_field_invalid_type(
                        "contains",
                        "bool_field",
                        vec![DataType::Text],
                        DataType::Boolean,
                    ),
                    ValidationError::filter_invalid_timestamp(
                        "gte",
                        "timestamp_field",
                        "invalid_timestamp",
                        chrono::DateTime::parse_from_rfc3339("invalid_timestamp").unwrap_err(),
                        source_kind,
                    ),
                    ValidationError::column_not_found("not_in_drilldown_or_metrics"),
                    ValidationError::duplicate_ordered_column("valid_for_duplicate_column"),
                    ValidationError::sort_not_found("not_in_schema"),
                    ValidationError::duplicate_sort("valid_for_duplicate_sort"),
                    ValidationError::ZeroLimit,
                ],
            ),
        ];

        for (query, schema, errs) in cases {
            let validation_errs =
                validate_extend(query, &schema).expect_err("invalid query passed validation");

            // using just `assert` doesn't say much about the not contained
            // error

            for err in errs.iter() {
                if !validation_errs.contains(&err) {
                    panic!(
                        "validation error not found:\n{:#?}\nin\n{:#?}",
                        err, validation_errs
                    );
                }
            }

            let errs_len = errs.len();
            let validation_errs_len = validation_errs.len();

            if errs_len > validation_errs_len {
                panic!(
                    "expected more errors than validation returned; extra:\n{:#?}",
                    errors_diff(&errs, &validation_errs)
                );
            } else if validation_errs_len > errs_len {
                panic!(
                    "validation returned more errors than expected; extra:\n{:#?}",
                    errors_diff(&validation_errs, &errs)
                )
            }

            if errs.len() != validation_errs.len() {}

            assert_eq!(errs.len(), validation_errs.len());
        }
    }

    /// Returns a list of validation errors that are part of errs_1, but not errs_2.
    fn errors_diff(errs_1: &[ValidationError], errs_2: &[ValidationError]) -> Vec<ValidationError> {
        errs_1
            .iter()
            .filter(|e| !errs_2.contains(e))
            .cloned()
            .collect()
    }

    #[test]
    fn test_valid_query() {
        let cases = vec![
            // minimal nested query
            (
                Query {
                    source: Some(Box::new(Query::with_metric_ops(
                        vec![MetricOp::row_count()],
                    ))),
                    metrics: vec![Metric {
                        name: None,
                        op: MetricOp::row_count(),
                        filters: vec![],
                    }],
                    drilldown: vec![],
                    filters: vec![],
                    columns: vec![],
                    sort: vec![],
                    limit: None,
                    totals: false,
                },
                schema_1(),
            ),
            // the opposite of the invalid query with all errors
            (
                Query {
                    metrics: vec![
                        Metric {
                            name: Some("valid_sum_type".to_string()),
                            op: MetricOp::Sum {
                                fields: vec![
                                    "number_field".to_string(),
                                    "number_field_2".to_string(),
                                ],
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("valid_avg_type".to_string()),
                            op: MetricOp::Avg {
                                field: "number_field".to_string(),
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("valid_quantile_number_type".to_string()),
                            op: MetricOp::Quantile {
                                field: "number_field".to_string(),
                                fraction: 0.0,
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("valid_quantile_timestamp_type".to_string()),
                            op: MetricOp::Quantile {
                                field: "timestamp_field".to_string(),
                                fraction: 1.0,
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("with_valid_filters".to_string()),
                            op: MetricOp::row_count(),
                            filters: vec![
                                Filter {
                                    field: Some("text_field".to_string()),
                                    kind: FilterKind::Equal("text_value".into()),
                                    negate: false,
                                },
                                Filter {
                                    field: Some("number_field".to_string()),
                                    kind: FilterKind::Lt(3.into()),
                                    negate: true,
                                },
                            ],
                        },
                    ],
                    drilldown: vec![Drilldown {
                        name: Some("test_drilldown".to_string()),
                        field: "number_field_2".to_string(),
                    }],
                    filters: vec![
                        Filter {
                            field: None,
                            kind: FilterKind::And(vec![
                                Filter {
                                    field: Some("number_field".to_string()),
                                    kind: FilterKind::Equal(2.into()),
                                    negate: false,
                                },
                                Filter {
                                    field: Some("text_field".to_string()),
                                    kind: FilterKind::Equal("value".into()),
                                    negate: true,
                                },
                            ]),
                            negate: true,
                        },
                        Filter {
                            field: None,
                            kind: FilterKind::Or(vec![
                                Filter {
                                    field: Some("bool_field".to_string()),
                                    kind: FilterKind::Equal(true.into()),
                                    negate: false,
                                },
                                Filter {
                                    field: Some("timestamp_field".to_string()),
                                    kind: FilterKind::Lt("2021-12-02T00:00:00.000Z".into()),
                                    negate: true,
                                },
                                Filter {
                                    field: Some("number_field".to_string()),
                                    kind: FilterKind::Gte(30.into()),
                                    negate: false,
                                },
                            ]),
                            negate: false,
                        },
                        Filter {
                            field: Some("text_field".to_string()),
                            kind: FilterKind::Equal(FilterValue::Null),
                            negate: false,
                        },
                        Filter {
                            field: Some("bool_field".to_string()),
                            kind: FilterKind::Equal(FilterValue::Null),
                            negate: false,
                        },
                        Filter {
                            field: Some("number_field".to_string()),
                            kind: FilterKind::Equal(FilterValue::Null),
                            negate: false,
                        },
                        Filter {
                            field: Some("timestamp_field".to_string()),
                            kind: FilterKind::Equal(FilterValue::Null),
                            negate: false,
                        },
                        Filter {
                            field: Some("text_field".to_string()),
                            kind: FilterKind::Gte("value".into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("bool_field".to_string()),
                            kind: FilterKind::Lte(true.into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("number_field".to_string()),
                            kind: FilterKind::Equal(1.into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("number_field".to_string()),
                            kind: FilterKind::Lt("23412.324".into()),
                            negate: true,
                        },
                        Filter {
                            field: Some("timestamp_field".to_string()),
                            kind: FilterKind::Gte("2020-02-20T20:20:20.202Z".into()),
                            negate: false,
                        },
                    ],
                    columns: vec![
                        "valid_avg_type".to_string(),
                        "test_drilldown".to_string(),
                        "valid_quantile_number_type".to_string(),
                    ],
                    sort: vec![
                        Sort {
                            field: "test_drilldown".to_string(),
                            direction: Direction::Desc,
                            nulls: Nulls::First,
                        },
                        Sort {
                            field: "valid_sum_type".to_string(),
                            direction: Direction::Asc,
                            nulls: Nulls::Last,
                        },
                    ],
                    limit: Some(10),
                    source: None,
                    totals: true,
                },
                Schema::with_fields(&[
                    ("text_field", DataType::Text),
                    ("bool_field", DataType::Boolean),
                    ("number_field", DataType::Number),
                    ("number_field_2", DataType::Number),
                    ("timestamp_field", DataType::Timestamp),
                ]),
            ),
            // nested query
            (
                Query {
                    source: Some(Box::new(Query {
                        source: Some(Box::new(Query {
                            source: None,
                            metrics: vec![
                                Metric {
                                    name: Some("number_sum".to_string()),
                                    op: MetricOp::Sum {
                                        fields: vec![
                                            "number_field".to_string(),
                                            "number_field_2".to_string(),
                                        ],
                                    },
                                    filters: vec![],
                                },
                                Metric {
                                    name: Some("timestamp_quantile".to_string()),
                                    op: MetricOp::Quantile {
                                        field: "timestamp_field".to_string(),
                                        fraction: 0.6,
                                    },
                                    filters: vec![],
                                },
                            ],
                            drilldown: vec![
                                Drilldown {
                                    name: Some("bool_drilldown".to_string()),
                                    field: "bool_field".to_string(),
                                },
                                Drilldown {
                                    name: Some("text_drilldown".to_string()),
                                    field: "text_field".to_string(),
                                },
                                Drilldown {
                                    name: Some("text_2_drilldown".to_string()),
                                    field: "text_field_2".to_string(),
                                },
                            ],
                            filters: vec![],
                            columns: vec![],
                            sort: vec![],
                            limit: None,
                            totals: false,
                        })),
                        metrics: vec![
                            Metric {
                                name: Some("number_sum_avg".to_string()),
                                op: MetricOp::Avg {
                                    field: "number_sum".to_string(),
                                },
                                filters: vec![],
                            },
                            Metric {
                                name: Some("number_sum_quantile".to_string()),
                                op: MetricOp::Quantile {
                                    field: "number_sum".to_string(),
                                    fraction: 0.3,
                                },
                                filters: vec![],
                            },
                            Metric {
                                name: Some("text_2_count_distinct".to_string()),
                                op: MetricOp::distinct_count(vec!["text_2_drilldown".to_string()]),
                                filters: vec![],
                            },
                        ],
                        drilldown: vec![
                            Drilldown {
                                name: Some("bool_drilldown".to_string()),
                                field: "bool_drilldown".to_string(),
                            },
                            Drilldown {
                                name: Some("text_drilldown".to_string()),
                                field: "text_drilldown".to_string(),
                            },
                        ],
                        filters: vec![],
                        columns: vec![],
                        sort: vec![],
                        limit: None,
                        totals: false,
                    })),
                    metrics: vec![
                        Metric {
                            name: Some("avg_quantile_sum".to_string()),
                            op: MetricOp::Sum {
                                fields: vec![
                                    "number_sum_avg".to_string(),
                                    "number_sum_quantile".to_string(),
                                ],
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("text_2_count_avg".to_string()),
                            op: MetricOp::Avg {
                                field: "text_2_count_distinct".to_string(),
                            },
                            filters: vec![],
                        },
                    ],
                    drilldown: vec![Drilldown {
                        name: Some("bool_drilldown".to_string()),
                        field: "bool_drilldown".to_string(),
                    }],
                    filters: vec![],
                    columns: vec![],
                    sort: vec![],
                    limit: Some(10),
                    totals: false,
                },
                Schema::with_fields(&[
                    ("number_field", DataType::Number),
                    ("number_field_2", DataType::Number),
                    ("bool_field", DataType::Boolean),
                    ("text_field", DataType::Text),
                    ("text_field_2", DataType::Text),
                    ("timestamp_field", DataType::Timestamp),
                ]),
            ),
        ];

        for (query, schema) in cases.into_iter() {
            validate_extend(query, &schema).unwrap();
        }
    }
}
