//! Util methods to work with query structs.
//! Placed here to separate from parsing logic.

use crate::parse::*;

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
            Percentile { .. } => "percentile",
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
            | Percentile { field, .. }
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
