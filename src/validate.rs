//! Query validation rules:
//!
//! all columns (metrics + drilldown):
//! * must have unique names
//! * all names in `query.columns` must be defined as metrics or drilldown
//! * `query.columns` must have no duplicates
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

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

use chrono::DateTime;
use serde_json::Value;

use crate::error::{ValidationError, ValidationListResult, ValidationResult};
use crate::parse::{Drilldown, Filter, FilterKind, MetricOp, Query};
use crate::schema::{DataType, Schema};

/// Default query nested sources capacity.
const DEF_SOURCE_CAP: usize = 16;
/// Default query validation error capacity.
const DEF_ERR_CAP: usize = 8;

/// Minimum subfilters that a filter combinator must contain.
const MIN_COMBINATOR_FILTERS: usize = 2;

// TODO:
// * validate that query has at least 1 metric
// * validate that metrics with field lists have at least 1 field
// * validate that filter values respect field data types
// * validate that AND/OR filters have at least 2 subfilters
// * validate that In filter has at least one value
// * validate that non-combinator filters have fields
// * validate that AND/OR filters have no field
// * validate metric ops applicable data types
// * sort fields exist
// * quantile metric fraction must be in [0, 1]
// * select item names are unique
// * validate that all filter values are either bool, number or string
// * validate that filters applied to timestamp fields are valid timestamps?
// * totals can be only be true in the main query and not in subqueries
// * all column names in `columns` must exist, either as drilldown or metrics
// * columns list should not have duplicates

/// A list of field names and their data types available for a query to use.
/// Can either be built from a schema or a combination of metrics and drilldowns
/// of a subquery.
pub struct AvailableFields<'f> {
    fields: HashMap<Cow<'f, str>, DataType>,
    source_kind: SourceKind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SourceKind {
    Schema { id: i64 },
    Subquery,
}

impl fmt::Display for SourceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceKind::Schema { id } => write!(f, "schema {}", id),
            SourceKind::Subquery => write!(f, "subquery"),
        }
    }
}

pub fn validate(query: &Query, schema: &Schema) -> ValidationListResult<()> {
    // make a list of all the queries involved by going through all the
    // nested ones (sources);
    // most nested source query will be last in the list so we can work
    // backwards to validate each one;
    let mut queries = Vec::with_capacity(DEF_SOURCE_CAP);

    // add the main query
    queries.push(query);

    // add all the subqueries
    let mut q = query;

    while let Some(source) = &q.source {
        queries.push(source.as_ref());
        q = source;
    }

    // validate the innermost query against the schema
    if let Some(query) = queries.pop() {
        validate_with_schema(query, schema)?;
    }

    // validate all the other queries against their sources
    while let Some(query) = queries.pop() {
        validate_with_source(query)?;
    }

    Ok(())
}

/// Validates a query starting from a schema.
/// If the schema's latest revision is not found, will return `Ok(())`.
fn validate_with_schema(query: &Query, schema: &Schema) -> ValidationListResult<()> {
    //let mut errors = Vec::with_capacity(DEF_ERR_CAP);

    // get the latest schema revision
    // TODO: handle multiple schema revisions
    //if let Some(revision) = schema.latest_rev() {
    // metric fields must exist
    //for metric in query.metrics.iter() {
    //for field in metric.op.fields() {
    //if !revision.has_field(field) {
    //errors.push(ValidationError::metric_schema_field_not_found(
    //metric, field, schema.id,
    //))
    //}
    //}
    //}

    //// drilldown fields must exist
    //for drilldown in query.drilldown.iter() {
    //if !revision.has_field(&drilldown.field) {
    //errors.push(ValidationError::drilldown_schema_field_not_found(
    //drilldown, schema.id,
    //))
    //}
    //}
    //}

    //if errors.is_empty() {
    //Ok(())
    //} else {
    //Err(errors)
    //}

    unimplemented!()
}

/// Validates a query against its source (subquery).
fn validate_with_source(query: &Query) -> ValidationListResult<()> {
    Ok(())
}

/// Validate drilldown and metrics.
fn validate_columns(query: &Query, schema: &Schema, errors: &mut Vec<ValidationError>) {
    // all drilldowns and metrics must have unique names
    // all names in `columns` must be defined as drilldown or metrics
    // names in `columns` must not repeat
}

/// Returns the list of available metric fields that this (sub)query exposes.
fn validate_metrics<'q>(
    query: &'q Query,
    available: &AvailableFields<'q>,
) -> ValidationListResult<AvailableFields<'q>> {
    // rules:
    // * query must have at least 1 metric
    // * all metric fields must exist in source (available_fields)
    // * each metric must be applied to fields with supported data types
    // * metrics with field lists (sum, count distinct) must have at least 1 field
    // * quantile fraction must be between 0 and 1
    // * filters must be valid, just like the query filters

    // must have at least 1 metric
    if query.metrics.is_empty() {
        return Err(vec![ValidationError::NoMetrics]);
    }

    // preallocate for drilldown fields as well
    let mut exposed_fields = HashMap::with_capacity(query.metrics.len() + query.drilldown.len());
    let mut errs = Vec::with_capacity(DEF_ERR_CAP);

    for metric in query.metrics.iter() {
        let metric_name = metric.final_name();

        let return_data_type = match &metric.op {
            MetricOp::Sum { fields } | MetricOp::CountDistinct { fields } => {
                if fields.is_empty() {
                    errs.push(ValidationError::metric_no_fields(metric_name.as_ref()));
                    continue;
                }

                for field in fields.iter() {
                    errs.extend(validate_number_field_metric(available, &metric_name, field));
                }

                DataType::Number
            }

            MetricOp::Avg { field } => {
                errs.extend(validate_number_field_metric(available, &metric_name, field));

                DataType::Number
            }

            MetricOp::RowCount => DataType::Number,

            MetricOp::Quantile { field, fraction } => {
                // fraction must be in [0.0, 1.0]
                if *fraction < 0.0 || *fraction > 1.0 {
                    errs.push(ValidationError::quantile_range(
                        metric_name.as_ref(),
                        *fraction,
                    ))
                }

                match available.fields.get(field.as_str()) {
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
                            available.source_kind,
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
        if let Err(mut filter_errs) = validate_filters(&metric.filters, available) {
            errs.append(&mut filter_errs);
        }

        // if insert returns Some it means that the key was already present,
        // which means that 2 metrics have the same name
        if exposed_fields
            .insert(metric_name.clone(), return_data_type)
            .is_some()
        {
            errs.push(ValidationError::duplicate_column(metric_name.as_ref()))
        }
    }

    if errs.is_empty() {
        Ok(AvailableFields {
            fields: exposed_fields,
            source_kind: SourceKind::Subquery,
        })
    } else {
        Err(errs)
    }
}

/// Validate a number metric field.
/// * must be of DataType::Number
/// * must exist in the list of available fields
///
/// Pushes errors to the given error list.
fn validate_number_field_metric(
    available: &AvailableFields<'_>,
    metric_name: &Cow<str>,
    field_name: &str,
) -> Option<ValidationError> {
    match available.fields.get(field_name) {
        // field data type must be Number
        Some(DataType::Number) => None,
        Some(dt) => Some(ValidationError::metric_field_invalid_type(
            metric_name.as_ref(),
            field_name,
            vec![DataType::Number],
            *dt,
        )),
        // field must be available in source
        None => Some(ValidationError::metric_field_not_found(
            metric_name.as_ref(),
            field_name,
            available.source_kind,
        )),
    }
}

fn validate_drilldown(query: &Query, schema: &Schema, errors: &mut Vec<ValidationError>) {}

fn validate_filters(
    filters: &[Filter],
    available: &AvailableFields<'_>,
) -> ValidationListResult<()> {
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
        return Ok(());
    }

    let mut errs = Vec::with_capacity(DEF_ERR_CAP);

    for filter in filters.iter() {
        match &filter.kind {
            FilterKind::And(subfilters) | FilterKind::Or(subfilters) => {
                // must not have a field
                if let Some(field) = &filter.field {
                    errs.push(ValidationError::filter_combinator_field(&field));
                }

                // must have the minimum amount of subfilters
                if subfilters.len() < MIN_COMBINATOR_FILTERS {
                    errs.push(ValidationError::FilterCombinatorSize);
                }

                // subfilters must be valid as well
                if let Err(mut subfilter_errs) = validate_filters(&subfilters, available) {
                    errs.append(&mut subfilter_errs);
                }
            }

            FilterKind::Equal(value)
            | FilterKind::Lt(value)
            | FilterKind::Lte(value)
            | FilterKind::Gt(value)
            | FilterKind::Gte(value) => match validate_filter_field(filter, available) {
                Ok((field, data_type)) => errs.extend(validate_filter_value(
                    field,
                    value,
                    &filter.kind,
                    data_type,
                    available.source_kind,
                )),
                Err(err) => errs.push(err),
            },

            FilterKind::In(values) => {
                // must have at least 1 value
                if values.is_empty() {
                    errs.push(ValidationError::FilterInEmpty);
                }

                match validate_filter_field(filter, available) {
                    Ok((field, data_type)) => {
                        for value in values {
                            errs.extend(validate_filter_value(
                                field,
                                value,
                                &filter.kind,
                                data_type,
                                available.source_kind,
                            ));
                        }
                    }
                    Err(err) => errs.push(err),
                }
            }

            FilterKind::Range(values) => match validate_filter_field(filter, available) {
                Ok((field, data_type)) => {
                    for value in values {
                        errs.extend(validate_filter_value(
                            field,
                            value,
                            &filter.kind,
                            data_type,
                            available.source_kind,
                        ));
                    }
                }
                Err(err) => errs.push(err),
            },
        }
    }

    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs)
    }
}

/// Validates that the filter has a field and it is available.
/// If found, returns the field and its data type.
fn validate_filter_field<'f>(
    filter: &'f Filter,
    available: &AvailableFields<'_>,
) -> ValidationResult<(&'f str, DataType)> {
    // filter must have field
    if let Some(field) = &filter.field {
        // field must be available in source
        match available.fields.get(field.as_str()) {
            Some(data_type) => Ok((field, *data_type)),
            None => Err(ValidationError::filter_field_not_found(
                filter.kind.as_str(),
                field.as_ref(),
                available.source_kind,
            )),
        }
    } else {
        Err(ValidationError::filter_missing_field(filter.kind.as_str()))
    }
}

fn validate_filter_value(
    field: &str,
    value: &Value,
    kind: &FilterKind,
    data_type: DataType,
    source_kind: SourceKind,
) -> Option<ValidationError> {
    // null values match any data type
    if !value.is_null() {
        match (value, data_type) {
            // valid combinations
            (Value::Number(_), DataType::Number)
            | (Value::Bool(_), DataType::Boolean)
            | (Value::String(_), DataType::Text) => {}
            // numbers can also be sent as strings
            (Value::String(s), DataType::Number) => {
                if s.parse::<f64>().is_err() {
                    return Some(ValidationError::filter_value_type(
                        kind.as_str(),
                        &field,
                        data_type,
                        source_kind,
                    ));
                }
            }
            // timestamp strings must be valid timestamps
            (Value::String(s), DataType::Timestamp) => {
                if let Err(err) = DateTime::parse_from_rfc3339(s) {
                    return Some(ValidationError::filter_invalid_timestamp(
                        kind.as_str(),
                        &field,
                        &s,
                        err,
                        source_kind,
                    ));
                }
            }
            // anything else is invalid
            _ => {
                return Some(ValidationError::filter_value_type(
                    kind.as_str(),
                    &field,
                    data_type,
                    source_kind,
                ));
            }
        }
    }

    None
}
