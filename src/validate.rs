use crate::error::{ValidationError, ValidationResult};
use crate::parse::Query;
use crate::schema::Schema;

/// Default query nested sources capacity.
const DEF_SOURCE_CAP: usize = 16;
/// Default query validation error capacity.
const DEF_ERR_CAP: usize = 8;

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

pub fn validate(query: &Query, schema: &Schema) -> ValidationResult<()> {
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
fn validate_with_schema(query: &Query, schema: &Schema) -> ValidationResult<()> {
    let mut errors = Vec::with_capacity(DEF_ERR_CAP);

    // get the latest schema revision
    // TODO: handle multiple schema revisions
    if let Some(revision) = schema.latest_rev() {
        // metric fields must exist
        for metric in query.metrics.iter() {
            for field in metric.op.fields() {
                if !revision.has_field(field) {
                    errors.push(ValidationError::metric_schema_field_not_found(
                        &metric.op, field, schema.id,
                    ))
                }
            }
        }

        // drilldown fields must exist
        for drilldown in query.drilldown.iter() {
            if !revision.has_field(&drilldown.field) {
                errors.push(ValidationError::drilldown_schema_field_not_found(
                    &drilldown.field,
                    schema.id,
                ))
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Validates a query against its source (subquery).
fn validate_with_source(query: &Query) -> ValidationResult<()> {
    Ok(())
}
