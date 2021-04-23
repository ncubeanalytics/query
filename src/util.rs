//! Util methods to work with query structs.
//! Placed here to separate from parsing logic.

use std::borrow::Cow;

use crate::parse::*;

/// Default metric default name capacity.
const DEF_NAME_CAP: usize = 64;

impl Metric {
    /// Compute a metric's default name.
    ///
    /// Default name starts with `metric_` followed by the metric op's name, and
    /// the list of fields separated by `_`.
    // FIXME: UNIT TEST
    pub fn default_name(&self) -> String {
        let mut name = String::with_capacity(DEF_NAME_CAP);

        name.push_str("metric_");
        name.push_str(&self.op.name());
        name.push('_');

        for field in self.op.fields() {
            name.push_str(field);
            name.push('_');
        }

        // remove the last _
        name.pop();

        name
    }

    /// Get the metric's final name.
    /// That is the user given name or, if metric has no user defined name,
    /// it's `default_name`.
    pub fn final_name(&self) -> Cow<str> {
        if let Some(name) = &self.name {
            Cow::Borrowed(name.as_str())
        } else {
            Cow::Owned(self.default_name())
        }
    }
}

impl Drilldown {
    /// Default name starts with `drilldown_` followed by the drilldown's field
    /// name.
    fn default_name(&self) -> String {
        let mut name = String::with_capacity(DEF_NAME_CAP);

        name.push_str("drilldown_");
        name.push_str(&self.field);

        name
    }

    /// Get the drilldown's final name.
    /// Either the user given name if given or the default one.
    pub fn final_name(&self) -> Cow<str> {
        if let Some(name) = &self.name {
            Cow::Borrowed(name.as_str())
        } else {
            Cow::Owned(self.default_name())
        }
    }
}

impl Filter {
    /// Default filter name starts with `filter_` followed by field if any,
    /// `not` if negated and kind name.
    ///
    /// Filter names are **not unique** within the same query.
    pub fn default_name(&self) -> String {
        let mut name = String::with_capacity(DEF_NAME_CAP);

        name.push_str("filter_");

        if let Some(field) = &self.field {
            name.push_str(&field);
            name.push('_');
        }

        if self.negate {
            name.push_str("not_");
        }

        name.push_str(self.kind.as_str());

        name
    }
}

impl FilterKind {
    fn as_str(&self) -> &str {
        use FilterKind::*;

        match self {
            And(_) => "and",
            Or(_) => "or",
            Equal(_) => "equal",
            In(_) => "in",
            Lt(_) => "lt",
            Lte(_) => "lte",
            Gt(_) => "gt",
            Gte(_) => "gte",
            Range(_) => "range",
        }
    }
}

impl MetricOp {
    /// Return an iterator over the operation's fields, if any.
    pub fn fields(&self) -> MetricOpFields {
        MetricOpFields::new(self)
    }

    /// Return a metric opertaion's type as a string.
    pub fn name(&self) -> String {
        use MetricOp::*;

        match self {
            Sum { .. } => "sum",
            Avg { .. } => "avg",
            CountDistinct { .. } => "count_distinct",
            RowCount => "row_count",
            Quantile { .. } => "quantile",
            First { .. } => "first",
            Last { .. } => "last",
            Nth { .. } => "nth",
            ArrayAgg { .. } => "array_agg",
            StringAgg { .. } => "string_agg",
        }
        .to_string()
    }
}

/// Iterator over a MetricOp's fields.
pub struct MetricOpFields<'m> {
    op: &'m MetricOp,
    index: usize,
}

impl<'m> MetricOpFields<'m> {
    fn new(op: &'m MetricOp) -> MetricOpFields<'m> {
        MetricOpFields { op, index: 0 }
    }
}

impl<'m> Iterator for MetricOpFields<'m> {
    type Item = &'m str;

    fn next(&mut self) -> Option<&'m str> {
        use MetricOp::*;

        let item = match self.op {
            Sum { fields } | CountDistinct { fields } => fields.get(self.index).map(String::as_str),

            Avg { field }
            | Quantile { field, .. }
            | First { field, .. }
            | Last { field, .. }
            | Nth { field, .. }
            | ArrayAgg { field, .. }
            | StringAgg { field, .. } => {
                // only return the field if this is the first iteration
                if self.index == 0 {
                    Some(field.as_str())
                } else {
                    None
                }
            }

            RowCount => None,
        };

        if item != None {
            self.index += 1;
        }

        item
    }
}
