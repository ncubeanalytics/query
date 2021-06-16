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
    pub fn as_str(&self) -> &str {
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

impl FilterValue {
    pub fn is_null(&self) -> bool {
        matches!(self, FilterValue::Null)
    }
}

impl Sort {
    /// Default sort name starts with `sort_` followed by field name, direction,
    /// `_nulls_` and `first/last`.
    pub fn default_name(&self) -> String {
        let mut name = String::with_capacity(DEF_NAME_CAP);

        name.push_str("sort_");

        name.push_str(&self.field);

        name.push('_');

        name.push_str(self.direction.as_str());

        name.push_str("_nulls_");

        name.push_str(self.nulls.as_str());

        name
    }
}

impl Direction {
    fn as_str(&self) -> &str {
        use Direction::*;

        match self {
            Asc => "asc",
            Desc => "desc",
        }
    }
}

impl Nulls {
    fn as_str(&self) -> &str {
        use Nulls::*;

        match self {
            Last => "last",
            First => "first",
        }
    }
}

impl MetricOp {
    /// Return an iterator over the operation's fields, if any.
    pub fn fields(&self) -> MetricOpFields {
        MetricOpFields::new(self)
    }

    /// Return a metric opertaion's type as a string.
    pub fn name(&self) -> &str {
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

#[cfg(test)]
pub mod test {
    use super::*;

    #[test]
    fn test_metric_name() {
        let cases = [
            (
                Metric {
                    name: Some("test_name".to_string()),
                    op: MetricOp::RowCount,
                    filters: vec![],
                },
                "test_name",
            ),
            (
                Metric::with_op(MetricOp::Sum { fields: vec![] }),
                "metric_sum",
            ),
            (
                Metric::with_op(MetricOp::Sum {
                    fields: vec!["field_1".to_string(), "field_2".to_string()],
                }),
                "metric_sum_field_1_field_2",
            ),
            (
                Metric::with_op(MetricOp::Avg {
                    field: "test_field".to_string(),
                }),
                "metric_avg_test_field",
            ),
            (
                Metric::with_op(MetricOp::CountDistinct {
                    fields: vec!["field_1".to_string(), "field_2".to_string()],
                }),
                "metric_count_distinct_field_1_field_2",
            ),
            (Metric::with_op(MetricOp::RowCount), "metric_row_count"),
            (
                Metric::with_op(MetricOp::Quantile {
                    field: "quantile_field".to_string(),
                    fraction: 1.0,
                }),
                "metric_quantile_quantile_field",
            ),
            (
                Metric::with_op(MetricOp::First {
                    field: "best_field".to_string(),
                    sort: vec![],
                }),
                "metric_first_best_field",
            ),
            (
                Metric::with_op(MetricOp::Last {
                    field: "field_for_last_test".to_string(),
                    sort: vec![],
                }),
                "metric_last_field_for_last_test",
            ),
            (
                Metric::with_op(MetricOp::Nth {
                    field: "field_nth_test".to_string(),
                    sort: vec![],
                    position: 10,
                }),
                "metric_nth_field_nth_test",
            ),
            (
                Metric::with_op(MetricOp::ArrayAgg {
                    field: "agg_this_field".to_string(),
                    sort: vec![],
                }),
                "metric_array_agg_agg_this_field",
            ),
            (
                Metric::with_op(MetricOp::StringAgg {
                    field: "field_to_string_agg".to_string(),
                    sort: vec![],
                }),
                "metric_string_agg_field_to_string_agg",
            ),
        ];

        for (metric, name) in cases.iter() {
            assert_eq!(metric.final_name(), *name);
        }
    }

    #[test]
    fn test_drilldown_name() {
        let cases = [
            (
                Drilldown {
                    name: Some("test_name".to_string()),
                    field: "some_field".to_string(),
                },
                "test_name",
            ),
            (
                Drilldown {
                    name: None,
                    field: "test_field_name".to_string(),
                },
                "drilldown_test_field_name",
            ),
        ];

        for (drilldown, name) in cases.iter() {
            assert_eq!(drilldown.final_name().as_ref(), *name);
        }
    }

    #[test]
    fn test_sort_name() {
        let cases = [
            (
                Sort {
                    field: "test".to_string(),
                    direction: Direction::Asc,
                    nulls: Nulls::Last,
                },
                "sort_test_asc_nulls_last",
            ),
            (
                Sort {
                    field: "test".to_string(),
                    direction: Direction::Desc,
                    nulls: Nulls::Last,
                },
                "sort_test_desc_nulls_last",
            ),
            (
                Sort {
                    field: "test".to_string(),
                    direction: Direction::Asc,
                    nulls: Nulls::First,
                },
                "sort_test_asc_nulls_first",
            ),
            (
                Sort {
                    field: "test".to_string(),
                    direction: Direction::Desc,
                    nulls: Nulls::First,
                },
                "sort_test_desc_nulls_first",
            ),
        ];

        for (sort, name) in cases.iter() {
            assert_eq!(sort.default_name(), *name);
        }
    }

    impl Metric {
        pub fn with_op(op: MetricOp) -> Metric {
            Metric {
                op,
                name: None,
                filters: vec![],
            }
        }
    }
}
