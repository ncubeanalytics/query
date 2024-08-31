use crate::query::{Drilldown, Filter, Metric, MetricOp, Query, Sort};
use crate::schema::{DataType, Field, Revision, Schema};

impl Drilldown {
    pub fn with_field(field: &str) -> Drilldown {
        Drilldown {
            name: None,
            field: field.to_string(),
        }
    }
    pub fn with_name(name: &str, field: &str) -> Drilldown {
        Drilldown {
            field: field.to_string(),
            name: Some(name.to_string()),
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

    pub fn with_name(name: &str) -> Metric {
        Metric {
            name: Some(name.to_string()),
            // op doesn't matter in this case.
            op: MetricOp::Sum { fields: vec![] },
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

/// Just return a schema with id 1.
pub fn schema_1() -> Schema {
    Schema {
        key: "1".to_owned(),
        tenant_id: 1,
        revision: Revision {
            revision: 0,
            fields: Default::default(),
        },
    }
}

impl Schema {
    pub fn with_fields(fields: &[(&str, DataType)]) -> Schema {
        Schema {
            key: "1".to_owned(),
            tenant_id: 1,
            revision: Revision::with_fields(fields),
        }
    }
}

impl Revision {
    fn with_fields(fields: &[(&str, DataType)]) -> Revision {
        Revision {
            revision: 1,
            fields: fields
                .iter()
                .map(|(name, data_type)| (name.to_string(), Field::with((name, *data_type))))
                .collect(),
        }
    }
}

impl Field {
    fn with((name, data_type): (&str, DataType)) -> Field {
        Field {
            name: name.to_owned(),
            data_type,
            required: false,
        }
    }
}

impl MetricOp {
    pub fn row_count() -> Self {
        MetricOp::Count {
            approximate: false,
            distinct_on: vec![],
        }
    }
    pub fn distinct_count(fields: Vec<String>) -> Self {
        MetricOp::Count {
            approximate: false,
            distinct_on: fields,
        }
    }
}
