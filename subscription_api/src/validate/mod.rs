use lib::query::Query;
use lib::schema::Schema;
use lib::validate::{validate_filters, SourceFields};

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

    if !query.drilldown.isempty() {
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
