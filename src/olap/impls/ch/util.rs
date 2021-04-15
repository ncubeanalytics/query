use std::collections::HashMap;

use crate::parse::{Metric, MetricOp, Query};
use crate::schema::Schema;

/// Default capacity for sql query String.
const DEF_SQL_CAP: usize = 1024;

/// Clickhouse parameter const data types.

//pub struct MetricParams

//pub fn metric_params(metric: &Metric, schema: &Schema) ->

/// A struct that contains the SQL query and its params to be sent to
/// Clickhouse.
#[derive(Debug)]
pub struct ClickhouseQuery {
    /// List of query params with name and value.
    pub params: HashMap<String, String>,
    /// The parametric SQL query.
    pub sql: String,
}

impl ClickhouseQuery {
    /// Add a list of metrics to the sql and params of a Clickhouse query.
    fn add_metrics(&mut self, metrics: &[Metric]) {
        let mut metrics = metrics.iter();

        // add first metric without a leading comma
        if let Some(metric) = metrics.next() {
            self.add_metric(metric);
        }

        for metric in metrics {
            self.sql.push(',');

            self.add_metric(metric);
        }
    }

    /// Add a metric to the sql and params of a Clickhouse query.
    /// Will prepend a comma if `leading_comma` is true.
    fn add_metric(&mut self, metric: &Metric) {
        use MetricOp::*;

        let metric_name = format!("metric_{}", metric.final_name());

        match &metric.op {
            Sum { fields } => {
                self.sql.push_str("sum(");
                self.add_metric_fields(&metric_name, &fields, '+');
            }

            Avg { field } => {
                self.sql.push_str("avg(");
                self.add_param(
                    &Self::metric_field_param_name(&metric_name, field),
                    field.clone(),
                    CHDataType::Identifier,
                );
            }

            CountDistinct { fields } => {
                self.sql.push_str("count(distinct ");
                self.add_metric_fields(&metric_name, &fields, ',');
            }

            RowCount => {
                // NOTE: Clickhouse `count()` is the same as `count(*)`.
                self.sql.push_str("count(")
            }

            Percentile { .. }
            | First { .. }
            | Last { .. }
            | Nth { .. }
            | ArrayAgg { .. }
            | StringAgg { .. } => unimplemented!(),
        }

        self.sql.push(')');
    }

    /// Add the list of metric fields to the sql query and parameters.
    fn add_metric_fields(&mut self, metric_name: &str, fields: &[String], separator: char) {
        let mut fields = fields.iter();

        // add the first field without separator
        if let Some(field) = fields.next() {
            self.add_param(
                &Self::metric_field_param_name(metric_name, field),
                field.to_owned(),
                CHDataType::Identifier,
            );
        }

        // add the remaining fields with separator between them
        for field in fields {
            self.sql.push(separator);

            self.add_param(
                &Self::metric_field_param_name(metric_name, field),
                field.to_owned(),
                CHDataType::Identifier,
            );
        }
    }

    /// Add a table name to the query.
    fn add_table(&mut self, name: &str) {
        let param_name = format!("table_{}", name);

        self.add_param(&param_name, name.to_owned(), CHDataType::Identifier);
    }

    fn add_param(&mut self, name: &str, value: String, data_type: CHDataType) {
        // add {param_name:param_data_type} to the sql string
        self.sql.push('{');
        self.sql.push_str(&name);
        self.sql.push(':');
        self.sql.push_str(data_type.as_str());
        self.sql.push('}');

        self.params.insert(format!("param_{}", name), value);
    }

    fn metric_field_param_name(metric_name: &str, field: &str) -> String {
        format!("{}_field_{}", metric_name, field)
    }
}

enum CHDataType {
    Identifier,
}

impl CHDataType {
    const IDENTIFIER: &'static str = "Identifier";

    fn as_str(&self) -> &str {
        use CHDataType::*;

        match self {
            Identifier => Self::IDENTIFIER,
        }
    }
}

// TODO: if query and/or schema are not needed after this transformation, take
// them by value.
impl From<(&Query, &Schema)> for ClickhouseQuery {
    fn from((query, schema): (&Query, &Schema)) -> ClickhouseQuery {
        let mut ch_query = ClickhouseQuery {
            sql: String::with_capacity(DEF_SQL_CAP),
            params: HashMap::with_capacity(
                query.metrics.len() + 1, // 1 for table name
            ),
        };

        ch_query.sql.push_str("SELECT ");

        ch_query.add_metrics(&query.metrics);

        ch_query.sql.push_str("\nFROM ");

        // insert schema table name
        ch_query.add_table(&schema.table_name());

        ch_query.sql.push_str("\nFORMAT JSON");

        ch_query
    }
}

impl Schema {
    pub fn table_name(&self) -> String {
        format!("table_{}", self.id)
    }
}

#[cfg(test)]
mod test {
    use super::*;

    use std::iter::FromIterator;

    #[test]
    fn test_metrics_ch_query() {
        let cases = [
            (
                Query::with_metrics(vec![Metric {
                    name: Some("sum_test".to_string()),
                    op: MetricOp::Sum {
                        fields: vec!["test".to_string()],
                    },
                    filters: vec![],
                }]),
                concat!(
                    "SELECT sum({metric_sum_test_field_test:Identifier})\n",
                    "FROM {table_table_1:Identifier}\n",
                    "FORMAT JSON"
                ),
                HashMap::<String, String>::from_iter(
                    vec![
                        (
                            "param_metric_sum_test_field_test".to_string(),
                            "test".to_string(),
                        ),
                        ("param_table_table_1".to_string(), "table_1".to_string()),
                    ]
                    .into_iter(),
                ),
            ),
            (
                Query::with_metrics(vec![Metric {
                    name: Some("avg_test".to_string()),
                    op: MetricOp::Avg {
                        field: "testing".to_string(),
                    },
                    filters: vec![],
                }]),
                concat!(
                    "SELECT avg({metric_avg_test_field_testing:Identifier})\n",
                    "FROM {table_table_1:Identifier}\n",
                    "FORMAT JSON"
                ),
                HashMap::from_iter(vec![
                    (
                        "param_metric_avg_test_field_testing".to_string(),
                        "testing".to_string(),
                    ),
                    ("param_table_table_1".to_string(), "table_1".to_string()),
                ]),
            ),
            (
                Query::with_metrics(vec![Metric {
                    name: Some("cd_test".to_string()),
                    op: MetricOp::CountDistinct {
                        fields: vec!["cd1".to_string(), "cd2".to_string()],
                    },
                    filters: vec![],
                }]),
                concat!(
                    "SELECT count(distinct {metric_cd_test_field_cd1:Identifier},",
                    "{metric_cd_test_field_cd2:Identifier})\n",
                    "FROM {table_table_1:Identifier}\n",
                    "FORMAT JSON"
                ),
                HashMap::from_iter(vec![
                    (
                        "param_metric_cd_test_field_cd1".to_string(),
                        "cd1".to_string(),
                    ),
                    (
                        "param_metric_cd_test_field_cd2".to_string(),
                        "cd2".to_string(),
                    ),
                    ("param_table_table_1".to_string(), "table_1".to_string()),
                ]),
            ),
            (
                Query::with_metrics(vec![Metric {
                    name: Some("rc_test".to_string()),
                    op: MetricOp::RowCount,
                    filters: vec![],
                }]),
                concat!(
                    "SELECT count()\n",
                    "FROM {table_table_1:Identifier}\n",
                    "FORMAT JSON"
                ),
                HashMap::from_iter(
                    vec![("param_table_table_1".to_string(), "table_1".to_string())].into_iter(),
                ),
            ),
            (
                Query::with_metrics(vec![
                    Metric {
                        name: Some("sum".to_string()),
                        op: MetricOp::Sum {
                            fields: vec!["sum1".to_string(), "sum2".to_string()],
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("avg".to_string()),
                        op: MetricOp::Avg {
                            field: "avg".to_string(),
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("cd".to_string()),
                        op: MetricOp::CountDistinct {
                            fields: vec!["cd1".to_string(), "cd2".to_string()],
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("rc".to_string()),
                        op: MetricOp::RowCount,
                        filters: vec![],
                    },
                ]),
                concat!(
                    "SELECT ",
                    "sum({metric_sum_field_sum1:Identifier}+{metric_sum_field_sum2:Identifier}),",
                    "avg({metric_avg_field_avg:Identifier}),",
                    "count(distinct {metric_cd_field_cd1:Identifier},",
                    "{metric_cd_field_cd2:Identifier}),",
                    "count()\n",
                    "FROM {table_table_1:Identifier}\n",
                    "FORMAT JSON"
                ),
                HashMap::from_iter(
                    vec![
                        (
                            "param_metric_sum_field_sum1".to_string(),
                            "sum1".to_string(),
                        ),
                        (
                            "param_metric_sum_field_sum2".to_string(),
                            "sum2".to_string(),
                        ),
                        ("param_metric_avg_field_avg".to_string(), "avg".to_string()),
                        ("param_metric_cd_field_cd1".to_string(), "cd1".to_string()),
                        ("param_metric_cd_field_cd2".to_string(), "cd2".to_string()),
                        ("param_table_table_1".to_string(), "table_1".to_string()),
                    ]
                    .into_iter(),
                ),
            ),
        ];

        let schema = Schema {
            id: 1,
            tenant_id: 1,
            revisions: HashMap::new(),
            latest_revision: 0,
        };

        for (query, sql, params) in cases.iter() {
            let ch_query = ClickhouseQuery::from((query, &schema));

            assert_eq!(&ch_query.sql, sql);
            assert_eq!(&ch_query.params, params);
        }
    }

    impl Query {
        fn with_metrics(metrics: Vec<Metric>) -> Query {
            Query {
                metrics,
                drilldown: Vec::new(),
                filters: Vec::new(),
                source: None,
                sort: Vec::new(),
                columns: Vec::new(),
                limit: None,
            }
        }
    }
}
