use std::collections::HashMap;

use lib::{
    query::{Drilldown, Filter, Metric, MetricOp, Query},
    validate::{ExtendedQueries, ExtendedQuery},
};

const DEF_SQL_CAP: usize = 2048;

pub struct Builder {
    /// The built SQL query.
    sql: String,
    /// Counter used to give unique names to CTEs/subqueries.
    subquery_counter: u32,
}

impl Builder {
    pub(super) fn new() -> Builder {
        Builder {
            sql: String::with_capacity(DEF_SQL_CAP),
            subquery_counter: 0,
        }
    }

    /// Returns the full query string with embedded values, no parameters.
    pub(super) fn build(&mut self, extended_queries: ExtendedQueries, table: &str) -> &str {
        assert!(!extended_queries.queries.is_empty());

        // In case this builder has been used previously.
        self.sql.clear();

        let (main_query, subqueries) = extended_queries.queries.split_last().unwrap();

        let main_source_name = if !subqueries.is_empty() {
            // Add all the subqueries as CTEs.
            self.add_cte_list(subqueries, table)
        } else {
            table.to_owned()
        };

        // Add the main query respecting requested order of columns if any.
        self.add_query(main_query, main_source_name, true);

        self.sql.as_str()
    }

    /// Returns the name of the last added CTE.
    fn add_cte_list(&mut self, subqueries: &[ExtendedQuery], table: &str) -> String {
        assert!(!subqueries.is_empty());

        self.sql.push_str("WITH\n");

        let mut source_name = table.to_owned();

        let mut subquery_iter = subqueries.iter();

        source_name = self.add_cte(subquery_iter.next().unwrap(), source_name);

        for subquery in subquery_iter {
            self.sql.push_str(",\n");
            source_name = self.add_cte(subquery, source_name);
        }

        self.sql.push('\n');

        source_name
    }

    /// Returns the name of the added CTE.
    fn add_cte(&mut self, query: &ExtendedQuery, source_name: String) -> String {
        let subquery_name = self.next_subquery_name();

        self.sql.push_str(&subquery_name);
        self.sql.push_str(" AS (\n");
        // Column order doesn't matter for CTEs.
        self.add_query(query, source_name, false);
        self.sql.push_str("\n)");

        subquery_name
    }

    fn add_query(
        &mut self,
        extended_query: &ExtendedQuery,
        source_name: String,
        order_columns: bool,
    ) {
        self.sql.push_str("SELECT ");
        self.add_select_columns(extended_query, order_columns);

        self.sql.push_str("\nFROM ");
        self.sql.push_str(&source_name);
    }

    /// Add the list of drilldown and metric names.
    /// If `order` will order them according to query.columns if any.
    /// When `order` any columns outside query.columns will be appended
    /// drilldown first, metrics second.
    fn add_select_columns(&mut self, extended_query: &ExtendedQuery, order: bool) {
        assert!(!extended_query.query.metrics.is_empty());

        if extended_query.query.columns.is_empty() || !order {
            self.add_select_drilldowns(&extended_query.query.drilldown);
            self.add_metrics(&extended_query.query.metrics);

            return;
        }

        let mut columns = get_ordered_columns(&extended_query.query);

        // There must be at least one column.
        self.add_column(columns.next().unwrap());

        for column in columns {
            self.sql.push(',');
            self.add_column(column);
        }
    }

    fn add_column<'c>(&mut self, column: Column<'c>) {
        match column {
            Column::Drilldown(drilldown) => self.add_select_drilldown(drilldown),
            Column::Metric(metric) => self.add_metric(metric),
        }
    }

    /// Considering that metrics must be listed after drilldown, the list ends
    /// with a comma.
    fn add_select_drilldowns(&mut self, drilldowns: &[Drilldown]) {
        for drilldown in drilldowns {
            self.add_select_drilldown(drilldown);
            self.sql.push(',');
        }
    }

    fn add_select_drilldown(&mut self, drilldown: &Drilldown) {
        self.sql.push_str(&drilldown.field);
        self.sql.push_str(" AS ");
        self.sql.push_str(drilldown.final_name());
    }

    fn add_metrics(&mut self, metrics: &[Metric]) {
        assert!(!metrics.is_empty());

        let mut metric_iter = metrics.iter();

        // Add first one without a leading comma.
        self.add_metric(metric_iter.next().unwrap());

        // Add the rest with commas.
        for metric in metric_iter {
            self.sql.push(',');
            self.add_metric(metric);
        }
    }

    fn add_metric(&mut self, metric: &Metric) {
        use MetricOp::*;

        match &metric.op {
            Avg { field } => self.add_agg_fn("AVG", &metric.filters, field),
            Max { field } => self.add_agg_fn("MAX", &metric.filters, field),
            Min { field } => self.add_agg_fn("MIN", &metric.filters, field),

            Sum { fields } => {
                assert!(!fields.is_empty());

                self.sql.push_str("SUM(");

                if metric.filters.is_empty() {
                    self.add_fields(fields, '+');
                } else {
                    // Filters => CASE.
                    self.add_case_filters(&metric.filters);
                    self.add_fields(fields, '+');
                    self.add_case_end();
                }
            }

            Count {
                approximate,
                distinct_on,
            } => {
                if distinct_on.is_empty() {
                    self.sql.push_str("COUNT(");

                    if metric.filters.is_empty() {
                        self.sql.push('*');
                    } else {
                        self.add_case_field(&metric.filters, "1");
                    }
                } else {
                    if *approximate {
                        self.sql.push_str("APPROX_COUNT_DISTINCT(");
                    } else {
                        self.sql.push_str("COUNT(DISTINCT ");
                    }

                    if metric.filters.is_empty() {
                        // APPROX_COUNT_DISTINCT only accepts fields as the first
                        // argument, so we must surround them with () in case there are
                        // multiple.
                        // For COUNT(DISTINCT it doesn't make a difference.
                        self.add_fields_surround(&distinct_on, ',');
                    } else {
                        // When using CASE with multiple fields the fields must be surrounded by ().
                        // For single fields it doesn't make a difference.
                        self.add_case_filters(&metric.filters);
                        self.add_fields_surround(&distinct_on, ',');
                        self.add_case_end();
                    }
                }
            }

            Quantile { field, fraction } => {
                // Spark names it "percentile", but it's practically quantile.
                // https://spark.apache.org/docs/latest/api/sql/#percentile
                self.add_agg_fn("PERCENTILE", &metric.filters, field);

                // Add the fraction/"percentage" argument.
                self.sql.push(',');
                self.sql.push_str(fraction.to_string().as_str());
            }

            First { .. } | Last { .. } | Nth { .. } | ArrayAgg { .. } | StringAgg { .. } => {
                unimplemented!()
            }
        }

        self.sql.push_str(") AS ");
        self.sql.push_str(metric.final_name().as_ref());
    }

    fn add_agg_fn(&mut self, fn_name: &str, filters: &[Filter], field: &str) {
        self.sql.push_str(fn_name);
        self.sql.push('(');

        if filters.is_empty() {
            self.sql.push_str(field);
        } else {
            self.add_case_field(filters, field);
        }
    }

    fn add_case_field(&mut self, filters: &[Filter], field: &str) {
        self.add_case_filters(filters);
        self.sql.push_str(field);
        self.add_case_end();
    }

    fn add_case_filters(&mut self, filters: &[Filter]) {
        self.sql.push_str("CASE WHEN ");
        self.add_filters(filters);
        self.sql.push_str(" THEN ");
    }

    fn add_case_end(&mut self) {
        self.sql.push_str(" END");
    }

    fn add_fields_surround(&mut self, fields: &[String], separator: char) {
        self.sql.push('(');
        self.add_fields(fields, separator);
        self.sql.push(')');
    }

    fn add_fields(&mut self, fields: &[String], separator: char) {
        assert!(!fields.is_empty());

        let mut field_iter = fields.iter();

        // Add the first without a separator.
        self.sql.push_str(field_iter.next().unwrap());

        // Add the rest with separators.
        for field in field_iter {
            self.sql.push(separator);
            self.sql.push_str(field);
        }
    }

    fn add_filters(&mut self, filters: &[Filter]) {
        unimplemented!()
    }

    fn add_filter(&mut self, filter: &Filter) {
        unimplemented!()
    }

    fn next_subquery_name(&mut self) -> String {
        let name = format!("subquery_{}", self.subquery_counter);

        self.subquery_counter += 1;

        name
    }
}

/// Column used for ordering drilldown and metrics based on query columns.
#[derive(Debug, Clone)]
enum Column<'c> {
    Drilldown(&'c Drilldown),
    Metric(&'c Metric),
}

fn get_ordered_columns<'q>(query: &'q Query) -> impl Iterator<Item = Column<'q>> {
    assert!(!query.columns.is_empty());

    // Index column positions by name.
    let mut index: HashMap<&str, usize> = query
        .columns
        .iter()
        .enumerate()
        .map(|(i, name)| (name.as_str(), i))
        .collect();

    let final_columns_len = query.drilldown.len() + query.metrics.len();

    let mut ordered_columns: Vec<Option<Column<'q>>> = Vec::with_capacity(final_columns_len);

    // Prepare insertion of defined columns.
    ordered_columns.resize(query.columns.len(), None);

    // Insert each drilldown either in it's place defined in query.columns or at the
    // end of the list.
    for drilldown in query.drilldown.iter() {
        let name = drilldown.final_name();
        let column = Some(Column::Drilldown(drilldown));

        if let Some(i) = index.remove(name) {
            ordered_columns[i] = column;
        } else {
            ordered_columns.push(column);
        }
    }

    // Same for metrics.
    for metric in query.metrics.iter() {
        let name = metric.final_name();
        let column = Some(Column::Metric(metric));

        if let Some(i) = index.remove(name.as_ref()) {
            ordered_columns[i] = column;
        } else {
            ordered_columns.push(column);
        }
    }

    // We should have exactly drilldown len + metrics len columns.
    assert_eq!(ordered_columns.len(), final_columns_len);
    // All defined columns should have been metrics or drilldowns which would
    // leave index empty.
    assert!(index.is_empty());

    // Remove the Option layer.
    ordered_columns.into_iter().map(Option::unwrap)
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    #[should_panic]
    fn test_empty_queries_panics() {
        // It is a programmer error to try to build a Spark SQL query with no
        // extended queries.
        let mut builder = Builder::new();

        builder.build(ExtendedQueries { queries: vec![] }, "test");
    }

    #[test]
    fn test_select_drilldown() {
        let cases = [
            (vec![Drilldown::with_field("dd")], "dd AS dd,"),
            (
                vec![
                    Drilldown::with_name("dd1_name", "dd1_field"),
                    Drilldown::with_field("dd2"),
                ],
                "dd1_field AS dd1_name,dd2 AS dd2,",
            ),
        ];

        for (drilldowns, sql) in cases {
            let mut builder = Builder::new();
            builder.add_select_drilldowns(&drilldowns);

            assert_eq!(builder.sql, sql);
        }
    }

    #[test]
    fn test_metric_no_filters() {
        let cases = [
            (
                Metric::with_op(MetricOp::Sum {
                    fields: vec!["sum_field".to_string()],
                }),
                "SUM(sum_field) AS sum_sum_field",
            ),
            (
                Metric::with_op(MetricOp::Sum {
                    fields: vec![
                        "sum_field_1".to_string(),
                        "sum_field_2".to_string(),
                        "sum_field_3".to_string(),
                    ],
                }),
                concat!(
                    "SUM(sum_field_1+sum_field_2+sum_field_3) AS ",
                    "sum_sum_field_1_sum_field_2_sum_field_3"
                ),
            ),
            (
                Metric::with_op(MetricOp::Avg {
                    field: "avg_field".to_string(),
                }),
                "AVG(avg_field) AS avg_avg_field",
            ),
            (
                Metric::with_op(MetricOp::Max {
                    field: "max_field".to_string(),
                }),
                "MAX(max_field) AS max_max_field",
            ),
            (
                Metric::with_op(MetricOp::Min {
                    field: "min_field".to_string(),
                }),
                "MIN(min_field) AS min_min_field",
            ),
            (
                Metric::with_op(MetricOp::Count {
                    approximate: false,
                    distinct_on: vec![],
                }),
                "COUNT(*) AS count",
            ),
            (
                Metric::with_op(MetricOp::Count {
                    approximate: false,
                    distinct_on: vec!["count_field".to_string()],
                }),
                "COUNT(DISTINCT (count_field)) AS count_distinct_count_field",
            ),
            (
                Metric::with_op(MetricOp::Count {
                    approximate: true,
                    distinct_on: vec![],
                }),
                "COUNT(*) AS count",
            ),
            (
                Metric::with_op(MetricOp::Count {
                    approximate: true,
                    distinct_on: vec!["count_field_1".to_string(), "count_field_2".to_string()],
                }),
                concat!(
                    "APPROX_COUNT_DISTINCT((count_field_1,count_field_2)) AS ",
                    "count_distinct_approx_count_field_1_count_field_2"
                ),
            ),
            (
                Metric::with_op(MetricOp::Quantile {
                    field: "quantile_field".to_string(),
                    fraction: 0.3876,
                }),
                "PERCENTILE(quantile_field,0.3876) AS quantile_quantile_field",
            ),
        ];

        for (metric, sql) in cases {
            let mut builder = Builder::new();
            builder.add_metric(&metric);

            assert_eq!(builder.sql, sql);
        }
    }

    #[test]
    fn test_add_metrics_no_filters() {
        let metrics = [
            Metric::with_op(MetricOp::Sum {
                fields: vec!["sum_1".to_string(), "sum_2".to_string()],
            }),
            Metric::with_op(MetricOp::Avg {
                field: "avg_field".to_string(),
            }),
            Metric::with_op(MetricOp::Max {
                field: "max_field".to_string(),
            }),
            Metric::with_op(MetricOp::Min {
                field: "min_field".to_string(),
            }),
            Metric::with_op(MetricOp::Count {
                approximate: false,
                distinct_on: vec![],
            }),
            Metric::with_op(MetricOp::Quantile {
                field: "quantile_field".to_string(),
                fraction: 0.1456,
            }),
        ];

        let sql = concat!(
            "SUM(sum_1+sum_2) AS sum_sum_1_sum_2,",
            "AVG(avg_field) AS avg_avg_field,",
            "MAX(max_field) AS max_max_field,",
            "MIN(min_field) AS min_min_field,",
            "COUNT(*) AS count,",
            "PERCENTILE(quantile_field,0.1456) AS quantile_quantile_field",
        );

        let mut builder = Builder::new();
        builder.add_metrics(&metrics);

        assert_eq!(builder.sql, sql);
    }

    #[test]
    #[should_panic]
    fn test_column_ordering_empty_panics() {
        let query = Query::with_columns(vec![], vec![], vec![]);

        _ = get_ordered_columns(&query);
    }

    #[test]
    #[should_panic]
    fn test_column_not_found_panics() {
        let query = Query::with_columns(
            vec![Metric::with_name("metric_1")],
            vec![],
            vec!["metric_2".to_string()],
        );

        _ = get_ordered_columns(&query);
    }

    #[test]
    fn test_column_ordering() {
        let query = Query::with_columns(
            vec![Metric::with_name("metric_1"), Metric::with_name("metric_2")],
            vec![
                Drilldown::with_field("drilldown_1"),
                Drilldown::with_field("drilldown_2"),
            ],
            vec!["metric_1".to_string(), "drilldown_2".to_string()],
        );

        let ordered_columns: Vec<_> = get_ordered_columns(&query).collect();

        // For some Rusty reason Column can't derive PartialEq, not even for testing,
        // so we have to find another way to check the values.
        match ordered_columns[0] {
            Column::Metric(metric) => assert_eq!(metric.final_name(), "metric_1"),
            _ => panic!("Column 0 must be metric_1."),
        }

        match ordered_columns[1] {
            Column::Drilldown(drilldown) => assert_eq!(drilldown.final_name(), "drilldown_2"),
            _ => panic!("Column 1 must be drilldown_2."),
        }

        match ordered_columns[2] {
            Column::Drilldown(drilldown) => assert_eq!(drilldown.final_name(), "drilldown_1"),
            _ => panic!("Column 2 must be drilldown_1."),
        }

        match ordered_columns[3] {
            Column::Metric(metric) => assert_eq!(metric.final_name(), "metric_2"),
            _ => panic!("Column 3 must be metric_2."),
        }
    }

    #[test]
    fn test_query_columns() {
        let query = Query::with_columns(
            vec![
                Metric::with_op(MetricOp::Max {
                    field: "max_field".to_string(),
                }),
                Metric::with_op(MetricOp::Sum {
                    fields: vec!["sum_1".to_string(), "sum_2".to_string()],
                }),
            ],
            vec![Drilldown::with_field("dd1"), Drilldown::with_field("dd2")],
            vec!["max_max_field".to_string(), "dd2".to_string()],
        );

        let extended_query = ExtendedQuery {
            query,
            source_fields: HashMap::new(),
        };

        let sql = "MAX(max_field) AS max_max_field,dd2 AS dd2,dd1 AS dd1,SUM(sum_1+sum_2) AS sum_sum_1_sum_2";

        let mut builder = Builder::new();
        builder.add_select_columns(&extended_query, true);

        assert_eq!(builder.sql, sql);
    }
}
