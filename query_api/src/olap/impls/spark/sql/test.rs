use super::*;

use lib::{
    query::{Drilldown, Metric, MetricOp, Query},
    validate::{ExtendedQueries, ExtendedQuery},
};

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

    let sql =
        "MAX(max_field) AS max_max_field,dd2 AS dd2,dd1 AS dd1,SUM(sum_1+sum_2) AS sum_sum_1_sum_2";

    let mut builder = Builder::new();
    builder.add_select_columns(&extended_query, true);

    assert_eq!(builder.sql, sql);
}
