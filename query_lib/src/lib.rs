//! Library containing reusable query types and logic for query services.

pub mod config;
pub mod parse;
pub mod util;

#[cfg(feature = "test_util")]
pub mod test_util {
    use crate::parse::{Drilldown, Filter, Metric, MetricOp, Query, Sort};

    impl Drilldown {
        pub fn with_field(field: &str) -> Drilldown {
            Drilldown {
                name: None,
                field: field.to_string(),
            }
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

    impl Query {
        pub fn with_metrics(metrics: Vec<Metric>) -> Query {
            Query {
                metrics,
                drilldown: Vec::new(),
                filters: Vec::new(),
                source: None,
                sort: Vec::new(),
                columns: Vec::new(),
                limit: None,
                totals: false,
            }
        }

        pub fn with_metric_ops(metric_ops: Vec<MetricOp>) -> Query {
            let metrics = metric_ops.into_iter().map(Metric::with_op).collect();

            Query::with_metrics(metrics)
        }

        pub fn with_drilldown(metric_ops: Vec<MetricOp>, drilldown: Vec<Drilldown>) -> Query {
            Query {
                drilldown,
                ..Query::with_metric_ops(metric_ops)
            }
        }

        pub fn with_filters(metric_ops: Vec<MetricOp>, filters: Vec<Filter>) -> Query {
            Query {
                filters,
                ..Query::with_metric_ops(metric_ops)
            }
        }

        pub fn with_sort(metric_ops: Vec<MetricOp>, sort: Vec<Sort>) -> Query {
            Query {
                sort,
                ..Query::with_metric_ops(metric_ops)
            }
        }

        pub fn with_limit(metric_ops: Vec<MetricOp>, limit: u32) -> Query {
            Query {
                limit: Some(limit),
                ..Query::with_metric_ops(metric_ops)
            }
        }

        pub fn with_source(metric_ops: Vec<MetricOp>, source: Query) -> Query {
            Query {
                source: Some(Box::new(source)),
                ..Query::with_metric_ops(metric_ops)
            }
        }

        pub fn with_totals(metric_ops: Vec<MetricOp>, drilldown: Vec<Drilldown>) -> Query {
            Query {
                drilldown,
                totals: true,
                ..Query::with_metric_ops(metric_ops)
            }
        }

        pub fn with_columns(
            metrics: Vec<Metric>,
            drilldown: Vec<Drilldown>,
            columns: Vec<String>,
        ) -> Query {
            Query {
                columns,
                drilldown,
                ..Query::with_metrics(metrics)
            }
        }
    }
}
