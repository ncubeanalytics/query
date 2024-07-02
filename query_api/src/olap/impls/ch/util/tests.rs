use super::*;

use std::iter::FromIterator;

use lib::query::Query;
use lib::schema::Schema;
use lib::test_util::*;
use lib::validate::validate_extend;

#[test]
fn test_metrics_clickhouse_query() {
    let table_name = "table_1";

    let cases = vec![
        (
            Query::with_metric_ops(vec![MetricOp::Sum {
                fields: vec!["test".to_string()],
            }]),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT sum({field_test:Identifier}) AS \"sum_test\"\n",
                "FROM {source_table_1:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_metric_ops(vec![MetricOp::Avg {
                field: "testing".to_string(),
            }]),
            Schema::with_fields(&[("testing", DataType::Number)]),
            concat!(
                "SELECT avg({field_testing:Identifier}) AS \"avg_testing\"\n",
                "FROM {source_table_1:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(vec![
                ("param_field_testing".to_string(), "testing".to_string()),
                ("param_source_table_1".to_string(), table_name.to_string()),
            ]),
        ),
        (
            Query::with_metric_ops(vec![MetricOp::distinct_count(vec![
                "cd1".to_string(),
                "cd2".to_string(),
            ])]),
            Schema::with_fields(&[("cd1", DataType::Text), ("cd2", DataType::Text)]),
            concat!(
                "SELECT count(distinct {field_cd1:Identifier},{field_cd2:Identifier})",
                " AS \"count_distinct_cd1_cd2\"\n",
                "FROM {source_table_1:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(vec![
                ("param_field_cd1".to_string(), "cd1".to_string()),
                ("param_field_cd2".to_string(), "cd2".to_string()),
                ("param_source_table_1".to_string(), table_name.to_string()),
            ]),
        ),
        (
            Query::with_metric_ops(vec![MetricOp::row_count()]),
            schema_1(),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![("param_source_table_1".to_string(), table_name.to_string())].into_iter(),
            ),
        ),
        (
            Query::with_metric_ops(vec![MetricOp::Quantile {
                field: "test_quantile".to_string(),
                fraction: 0.321,
            }]),
            Schema::with_fields(&[("test_quantile", DataType::Timestamp)]),
            concat!(
                "SELECT quantile(0.321)({field_test_quantile:Identifier}) AS ",
                "\"quantile_test_quantile\"\n",
                "FROM {source_table_1:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    (
                        "param_field_test_quantile".to_string(),
                        "test_quantile".to_string(),
                    ),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_metric_ops(vec![
                MetricOp::Sum {
                    fields: vec!["sum1".to_string(), "sum2".to_string()],
                },
                MetricOp::Avg {
                    field: "avg".to_string(),
                },
                MetricOp::distinct_count(vec!["cd1".to_string(), "cd2".to_string()]),
                MetricOp::row_count(),
                MetricOp::Quantile {
                    field: "quantile".to_string(),
                    fraction: 0.1234,
                },
            ]),
            Schema::with_fields(&[
                ("sum1", DataType::Number),
                ("sum2", DataType::Number),
                ("avg", DataType::Number),
                ("cd1", DataType::Text),
                ("cd2", DataType::Text),
                ("quantile", DataType::Number),
            ]),
            concat!(
                "SELECT ",
                "sum({field_sum1:Identifier}+{field_sum2:Identifier})",
                " AS \"sum_sum1_sum2\",",
                "avg({field_avg:Identifier}) AS \"avg_avg\",",
                "count(distinct {field_cd1:Identifier},",
                "{field_cd2:Identifier}) AS \"count_distinct_cd1_cd2\",",
                "count() AS \"count\",",
                "quantile(0.1234)({field_quantile:Identifier}) AS ",
                "\"quantile_quantile\"\n",
                "FROM {source_table_1:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_sum1".to_string(), "sum1".to_string()),
                    ("param_field_sum2".to_string(), "sum2".to_string()),
                    ("param_field_avg".to_string(), "avg".to_string()),
                    ("param_field_cd1".to_string(), "cd1".to_string()),
                    ("param_field_cd2".to_string(), "cd2".to_string()),
                    ("param_field_quantile".to_string(), "quantile".to_string()),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
    ];

    for (query, schema, sql, params) in cases {
        let ch_query =
            ClickhouseQuery::build(&validate_extend(query, &schema).unwrap(), table_name);

        assert_eq!(&ch_query.sql, sql);
        assert_eq!(ch_query.params, params);
    }
}

#[test]
fn test_metric_filters_clickhouse_query() {
    let table_name = "table_1";
    let cases = vec![
        (
            Query::with_metrics(vec![Metric {
                name: None,
                op: MetricOp::Sum {
                    fields: vec!["field_1".to_string(), "field_2".to_string()],
                },
                filters: vec![Filter {
                    field: Some("field_3".to_string()),
                    kind: FilterKind::Equal(FilterValue::Null),
                    negate: false,
                }],
            }]),
            Schema::with_fields(&[
                ("field_1", DataType::Number),
                ("field_2", DataType::Number),
                ("field_3", DataType::Text),
            ]),
            concat!(
                "SELECT sumIf({field_field_1:Identifier}+{field_field_2:Identifier},",
                "{field_field_3:Identifier} IS NULL) AS \"sum_field_1_field_2\"\n",
                "FROM {source_table_1:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    ("param_field_field_1".to_string(), "field_1".to_string()),
                    ("param_field_field_2".to_string(), "field_2".to_string()),
                    ("param_field_field_3".to_string(), "field_3".to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_metrics(vec![Metric {
                name: None,
                op: MetricOp::row_count(),
                filters: vec![
                    Filter {
                        field: Some("filter_field".to_string()),
                        kind: FilterKind::Lt(20.into()),
                        negate: false,
                    },
                    Filter {
                        field: Some("time_field".to_string()),
                        kind: FilterKind::Equal("2020-02-02T00:00:00.000Z".into()),
                        negate: false,
                    },
                ],
            }]),
            Schema::with_fields(&[
                ("filter_field", DataType::Number),
                ("time_field", DataType::Timestamp),
            ]),
            concat!(
                "SELECT countIf({field_filter_field:Identifier}<",
                "{filter_0_filter_filter_field_lt_value:Double} AND ",
                "{field_time_field:Identifier}=",
                "parseDateTimeBestEffort({filter_1_filter_time_field_equal_value:Text}))",
                " AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    (
                        "param_field_filter_field".to_string(),
                        "filter_field".to_string(),
                    ),
                    (
                        "param_filter_0_filter_filter_field_lt_value".to_string(),
                        "20".to_string(),
                    ),
                    (
                        "param_field_time_field".to_string(),
                        "time_field".to_string(),
                    ),
                    (
                        "param_filter_1_filter_time_field_equal_value".to_string(),
                        "2020-02-02T00:00:00.000Z".to_string(),
                    ),
                ]
                .into_iter(),
            ),
        ),
    ];

    for (query, schema, sql, params) in cases {
        let ch_query =
            ClickhouseQuery::build(&validate_extend(query, &schema).unwrap(), table_name);

        assert_eq!(&ch_query.sql, sql);
        assert_eq!(ch_query.params, params);
    }
}

#[test]
fn test_drilldown_clickhouse_query() {
    let table_name = "table_1";
    let cases = vec![
        (
            Query::with_metric_ops(vec![MetricOp::row_count()]),
            schema_1(),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![("param_source_table_1".to_string(), table_name.to_string())].into_iter(),
            ),
        ),
        (
            Query::with_drilldown(
                vec![MetricOp::row_count()],
                vec![Drilldown::with_field("test_drilldown")],
            ),
            Schema::with_fields(&[("test_drilldown", DataType::Text)]),
            concat!(
                "SELECT {field_test_drilldown:Identifier} AS \"test_drilldown\"",
                ",count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "GROUP BY {field_test_drilldown:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(vec![
                (
                    "param_field_test_drilldown".to_string(),
                    "test_drilldown".to_string(),
                ),
                ("param_source_table_1".to_string(), table_name.to_string()),
            ]),
        ),
        (
            Query::with_totals(
                vec![MetricOp::row_count()],
                vec![Drilldown::with_field("test_drilldown")],
            ),
            Schema::with_fields(&[("test_drilldown", DataType::Text)]),
            concat!(
                "SELECT {field_test_drilldown:Identifier} AS \"test_drilldown\"",
                ",count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "GROUP BY {field_test_drilldown:Identifier} WITH TOTALS\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(vec![
                (
                    "param_field_test_drilldown".to_string(),
                    "test_drilldown".to_string(),
                ),
                ("param_source_table_1".to_string(), table_name.to_string()),
            ]),
        ),
        (
            Query::with_drilldown(
                vec![MetricOp::Avg {
                    field: "test_field".to_string(),
                }],
                vec![
                    Drilldown::with_field("test_field"),
                    Drilldown::with_field("test_drilldown_1"),
                    Drilldown::with_field("test_drilldown_2"),
                ],
            ),
            Schema::with_fields(&[
                ("test_field", DataType::Number),
                ("test_drilldown_1", DataType::Text),
                ("test_drilldown_2", DataType::Text),
            ]),
            concat!(
                "SELECT {field_test_field:Identifier} AS \"test_field\",",
                "{field_test_drilldown_1:Identifier} AS \"test_drilldown_1\",",
                "{field_test_drilldown_2:Identifier} AS \"test_drilldown_2\",",
                "avg({field_test_field:Identifier}) AS \"avg_test_field\"\n",
                "FROM {source_table_1:Identifier}\n",
                "GROUP BY {field_test_field:Identifier},{field_test_drilldown_1:Identifier},",
                "{field_test_drilldown_2:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    (
                        "param_field_test_field".to_string(),
                        "test_field".to_string(),
                    ),
                    (
                        "param_field_test_drilldown_1".to_string(),
                        "test_drilldown_1".to_string(),
                    ),
                    (
                        "param_field_test_drilldown_2".to_string(),
                        "test_drilldown_2".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_totals(
                vec![MetricOp::Avg {
                    field: "test_field".to_string(),
                }],
                vec![
                    Drilldown::with_field("test_field"),
                    Drilldown::with_field("test_drilldown_1"),
                    Drilldown::with_field("test_drilldown_2"),
                ],
            ),
            Schema::with_fields(&[
                ("test_field", DataType::Number),
                ("test_drilldown_1", DataType::Text),
                ("test_drilldown_2", DataType::Text),
            ]),
            concat!(
                "SELECT {field_test_field:Identifier} AS \"test_field\",",
                "{field_test_drilldown_1:Identifier} AS \"test_drilldown_1\",",
                "{field_test_drilldown_2:Identifier} AS \"test_drilldown_2\",",
                "avg({field_test_field:Identifier}) AS \"avg_test_field\"\n",
                "FROM {source_table_1:Identifier}\n",
                "GROUP BY {field_test_field:Identifier},{field_test_drilldown_1:Identifier},",
                "{field_test_drilldown_2:Identifier} WITH TOTALS\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    (
                        "param_field_test_field".to_string(),
                        "test_field".to_string(),
                    ),
                    (
                        "param_field_test_drilldown_1".to_string(),
                        "test_drilldown_1".to_string(),
                    ),
                    (
                        "param_field_test_drilldown_2".to_string(),
                        "test_drilldown_2".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
    ];

    for (query, schema, sql, params) in cases {
        let ch_query =
            ClickhouseQuery::build(&validate_extend(query, &schema).unwrap(), table_name);

        assert_eq!(&ch_query.sql, sql);
        assert_eq!(ch_query.params, params);
    }
}

#[test]
fn test_filters_clickhouse_query() {
    let table_name = "table_1";
    let cases = vec![
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Equal(1.into()),
                    negate: false,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE {field_test:Identifier}={filter_0_filter_test_equal_value:Double}\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_equal_value".to_string(),
                        "1".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Equal(1.into()),
                    negate: true,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "{field_test:Identifier}!={filter_0_filter_test_not_equal_value:Double}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_not_equal_value".to_string(),
                        "1".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Equal(FilterValue::Null),
                    negate: false,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE {field_test:Identifier} IS NULL\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Equal(FilterValue::Null),
                    negate: true,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE {field_test:Identifier} IS NOT NULL\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::In(vec![1.into(), 2.into(), 3.into()]),
                    negate: false,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "{field_test:Identifier} IN[",
                "{filter_0_filter_test_in_value:Double},",
                "{filter_1_filter_test_in_value:Double},",
                "{filter_2_filter_test_in_value:Double}",
                "]\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_in_value".to_string(),
                        "1".to_string(),
                    ),
                    (
                        "param_filter_1_filter_test_in_value".to_string(),
                        "2".to_string(),
                    ),
                    (
                        "param_filter_2_filter_test_in_value".to_string(),
                        "3".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::In(vec![1.into(), 2.into(), 3.into()]),
                    negate: true,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "{field_test:Identifier} NOT IN[",
                "{filter_0_filter_test_not_in_value:Double},",
                "{filter_1_filter_test_not_in_value:Double},",
                "{filter_2_filter_test_not_in_value:Double}",
                "]\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_not_in_value".to_string(),
                        "1".to_string(),
                    ),
                    (
                        "param_filter_1_filter_test_not_in_value".to_string(),
                        "2".to_string(),
                    ),
                    (
                        "param_filter_2_filter_test_not_in_value".to_string(),
                        "3".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Lt(10.into()),
                    negate: false,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "{field_test:Identifier}<{filter_0_filter_test_lt_value:Double}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_lt_value".to_string(),
                        "10".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Lt(20.into()),
                    negate: true,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "NOT {field_test:Identifier}<{filter_0_filter_test_not_lt_value:Double}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_not_lt_value".to_string(),
                        "20".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Lte(10.into()),
                    negate: false,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "{field_test:Identifier}<={filter_0_filter_test_lte_value:Double}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_lte_value".to_string(),
                        "10".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Lte(20.into()),
                    negate: true,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "NOT {field_test:Identifier}<={filter_0_filter_test_not_lte_value:Double}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_not_lte_value".to_string(),
                        "20".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Gt(100.into()),
                    negate: false,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "{field_test:Identifier}>{filter_0_filter_test_gt_value:Double}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_gt_value".to_string(),
                        "100".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Gt(200.into()),
                    negate: true,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "NOT {field_test:Identifier}>{filter_0_filter_test_not_gt_value:Double}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_not_gt_value".to_string(),
                        "200".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Gte(100.into()),
                    negate: false,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "{field_test:Identifier}>={filter_0_filter_test_gte_value:Double}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_gte_value".to_string(),
                        "100".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Gte(200.into()),
                    negate: true,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "NOT {field_test:Identifier}>={filter_0_filter_test_not_gte_value:Double}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_not_gte_value".to_string(),
                        "200".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: Some("test".to_string()),
                    kind: FilterKind::Range([300.into(), 700.into()]),
                    negate: false,
                }],
            ),
            Schema::with_fields(&[("test", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "({field_test:Identifier}>={filter_0_filter_test_range_value:Double}",
                " AND ",
                "{field_test:Identifier}<={filter_1_filter_test_range_value:Double})\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test".to_string(), "test".to_string()),
                    (
                        "param_filter_0_filter_test_range_value".to_string(),
                        "300".to_string(),
                    ),
                    (
                        "param_filter_1_filter_test_range_value".to_string(),
                        "700".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![
                    Filter {
                        field: Some("test_1".to_string()),
                        kind: FilterKind::Equal(1.into()),
                        negate: false,
                    },
                    Filter {
                        field: Some("test_2".to_string()),
                        kind: FilterKind::Equal(FilterValue::Null),
                        negate: true,
                    },
                ],
            ),
            Schema::with_fields(&[("test_1", DataType::Number), ("test_2", DataType::Text)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "{field_test_1:Identifier}={filter_0_filter_test_1_equal_value:Double}",
                " AND ",
                "{field_test_2:Identifier} IS NOT NULL\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test_1".to_string(), "test_1".to_string()),
                    ("param_field_test_2".to_string(), "test_2".to_string()),
                    (
                        "param_filter_0_filter_test_1_equal_value".to_string(),
                        "1".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: None,
                    kind: FilterKind::And(vec![
                        Filter {
                            field: Some("test_1".to_string()),
                            kind: FilterKind::Equal(1.into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("test_2".to_string()),
                            kind: FilterKind::Equal(FilterValue::Null),
                            negate: true,
                        },
                    ]),
                    negate: false,
                }],
            ),
            Schema::with_fields(&[("test_1", DataType::Number), ("test_2", DataType::Text)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "({field_test_1:Identifier}={filter_0_filter_test_1_equal_value:Double}",
                " AND ",
                "{field_test_2:Identifier} IS NOT NULL)\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test_1".to_string(), "test_1".to_string()),
                    ("param_field_test_2".to_string(), "test_2".to_string()),
                    (
                        "param_filter_0_filter_test_1_equal_value".to_string(),
                        "1".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: None,
                    kind: FilterKind::And(vec![
                        Filter {
                            field: Some("test_1".to_string()),
                            kind: FilterKind::Equal(1.into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("test_2".to_string()),
                            kind: FilterKind::Equal(FilterValue::Null),
                            negate: true,
                        },
                    ]),
                    negate: true,
                }],
            ),
            Schema::with_fields(&[("test_1", DataType::Number), ("test_2", DataType::Text)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "NOT({field_test_1:Identifier}={filter_0_filter_test_1_equal_value:Double}",
                " AND ",
                "{field_test_2:Identifier} IS NOT NULL)\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test_1".to_string(), "test_1".to_string()),
                    ("param_field_test_2".to_string(), "test_2".to_string()),
                    (
                        "param_filter_0_filter_test_1_equal_value".to_string(),
                        "1".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: None,
                    kind: FilterKind::Or(vec![
                        Filter {
                            field: Some("test_1".to_string()),
                            kind: FilterKind::Equal(1.into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("test_2".to_string()),
                            kind: FilterKind::Equal(FilterValue::Null),
                            negate: true,
                        },
                    ]),
                    negate: false,
                }],
            ),
            Schema::with_fields(&[("test_1", DataType::Number), ("test_2", DataType::Text)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "({field_test_1:Identifier}={filter_0_filter_test_1_equal_value:Double}",
                " OR ",
                "{field_test_2:Identifier} IS NOT NULL)\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test_1".to_string(), "test_1".to_string()),
                    ("param_field_test_2".to_string(), "test_2".to_string()),
                    (
                        "param_filter_0_filter_test_1_equal_value".to_string(),
                        "1".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![Filter {
                    field: None,
                    kind: FilterKind::Or(vec![
                        Filter {
                            field: Some("test_1".to_string()),
                            kind: FilterKind::Equal(1.into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("test_2".to_string()),
                            kind: FilterKind::Equal(FilterValue::Null),
                            negate: true,
                        },
                    ]),
                    negate: true,
                }],
            ),
            Schema::with_fields(&[("test_1", DataType::Number), ("test_2", DataType::Text)]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE ",
                "NOT({field_test_1:Identifier}={filter_0_filter_test_1_equal_value:Double}",
                " OR ",
                "{field_test_2:Identifier} IS NOT NULL)\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_test_1".to_string(), "test_1".to_string()),
                    ("param_field_test_2".to_string(), "test_2".to_string()),
                    (
                        "param_filter_0_filter_test_1_equal_value".to_string(),
                        "1".to_string(),
                    ),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_filters(
                vec![MetricOp::row_count()],
                vec![
                    Filter {
                        field: None,
                        negate: false,
                        kind: FilterKind::Or(vec![
                            Filter {
                                field: Some("test_1".to_string()),
                                kind: FilterKind::Equal(20.into()),
                                negate: false,
                            },
                            Filter {
                                field: Some("test_2".to_string()),
                                kind: FilterKind::Lt("2020-02-02T20:20:20.200Z".into()),
                                negate: false,
                            },
                            Filter {
                                field: None,
                                negate: true,
                                kind: FilterKind::And(vec![
                                    Filter {
                                        field: None,
                                        negate: false,
                                        kind: FilterKind::Or(vec![
                                            Filter {
                                                field: Some("test_8".to_string()),
                                                kind: FilterKind::Lt(
                                                    "2019-01-01T00:00:00.000Z".into(),
                                                ),
                                                negate: false,
                                            },
                                            Filter {
                                                field: Some("test_8".to_string()),
                                                kind: FilterKind::Gte(
                                                    "2020-01-01T00:00:00.000Z".into(),
                                                ),
                                                negate: false,
                                            },
                                        ]),
                                    },
                                    Filter {
                                        field: Some("test_1".to_string()),
                                        kind: FilterKind::Gt(30.into()),
                                        negate: true,
                                    },
                                    Filter {
                                        field: Some("test_3".to_string()),
                                        kind: FilterKind::Range([100.into(), 300.into()]),
                                        negate: false,
                                    },
                                    Filter {
                                        field: Some("test_4".to_string()),
                                        kind: FilterKind::In(vec![
                                            12.into(),
                                            23.into(),
                                            34.into(),
                                            45.into(),
                                            56.into(),
                                        ]),
                                        negate: true,
                                    },
                                    Filter {
                                        field: None,
                                        negate: true,
                                        kind: FilterKind::Or(vec![
                                            Filter {
                                                field: Some("test_4".to_string()),
                                                kind: FilterKind::Lte(15.into()),
                                                negate: false,
                                            },
                                            Filter {
                                                field: Some("test_5".to_string()),
                                                kind: FilterKind::Gte(335.into()),
                                                negate: true,
                                            },
                                            Filter {
                                                field: Some("test_6".to_string()),
                                                kind: FilterKind::Equal(FilterValue::Null),
                                                negate: true,
                                            },
                                            Filter {
                                                field: Some("test_9".to_string()),
                                                kind: FilterKind::In(vec![
                                                    "first_value".into(),
                                                    "second_value".into(),
                                                    "third_value".into(),
                                                ]),
                                                negate: false,
                                            },
                                        ]),
                                    },
                                ]),
                            },
                        ]),
                    },
                    Filter {
                        field: Some("test_7".to_string()),
                        kind: FilterKind::Equal(FilterValue::Null),
                        negate: false,
                    },
                ],
            ),
            Schema::with_fields(&[
                ("test_1", DataType::Number),
                ("test_2", DataType::Timestamp),
                ("test_3", DataType::Number),
                ("test_4", DataType::Number),
                ("test_5", DataType::Number),
                ("test_6", DataType::Boolean),
                ("test_7", DataType::Text),
                ("test_8", DataType::Timestamp),
                ("test_9", DataType::Text),
            ]),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "WHERE (",
                "{field_test_1:Identifier}={filter_0_filter_test_1_equal_value:Double} OR ",
                "{field_test_2:Identifier}<",
                "parseDateTimeBestEffort({filter_1_filter_test_2_lt_value:Text}) OR ",
                "NOT(",
                "(",
                "{field_test_8:Identifier}<",
                "parseDateTimeBestEffort({filter_2_filter_test_8_lt_value:Text}) OR ",
                "{field_test_8:Identifier}>=",
                "parseDateTimeBestEffort({filter_3_filter_test_8_gte_value:Text})",
                ") AND ",
                "NOT ",
                "{field_test_1:Identifier}>{filter_4_filter_test_1_not_gt_value:Double} AND ",
                "({field_test_3:Identifier}>={filter_5_filter_test_3_range_value:Double} AND ",
                "{field_test_3:Identifier}<={filter_6_filter_test_3_range_value:Double}) AND ",
                "{field_test_4:Identifier} NOT IN[",
                "{filter_7_filter_test_4_not_in_value:Double},",
                "{filter_8_filter_test_4_not_in_value:Double},",
                "{filter_9_filter_test_4_not_in_value:Double},",
                "{filter_10_filter_test_4_not_in_value:Double},",
                "{filter_11_filter_test_4_not_in_value:Double}] AND ",
                "NOT(",
                "{field_test_4:Identifier}<={filter_12_filter_test_4_lte_value:Double} OR ",
                "NOT ",
                "{field_test_5:Identifier}>={filter_13_filter_test_5_not_gte_value:Double} OR ",
                "{field_test_6:Identifier} IS NOT NULL OR ",
                "{field_test_9:Identifier} IN[",
                "{filter_14_filter_test_9_in_value:Text},",
                "{filter_15_filter_test_9_in_value:Text},",
                "{filter_16_filter_test_9_in_value:Text}]",
                ")",
                ")",
                ") ",
                "AND {field_test_7:Identifier} IS NULL\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    ("param_field_test_1".to_string(), "test_1".to_string()),
                    ("param_field_test_2".to_string(), "test_2".to_string()),
                    ("param_field_test_3".to_string(), "test_3".to_string()),
                    ("param_field_test_4".to_string(), "test_4".to_string()),
                    ("param_field_test_5".to_string(), "test_5".to_string()),
                    ("param_field_test_6".to_string(), "test_6".to_string()),
                    ("param_field_test_7".to_string(), "test_7".to_string()),
                    ("param_field_test_8".to_string(), "test_8".to_string()),
                    ("param_field_test_9".to_string(), "test_9".to_string()),
                    (
                        "param_filter_0_filter_test_1_equal_value".to_string(),
                        "20".to_string(),
                    ),
                    (
                        "param_filter_1_filter_test_2_lt_value".to_string(),
                        "2020-02-02T20:20:20.200Z".to_string(),
                    ),
                    (
                        "param_filter_2_filter_test_8_lt_value".to_string(),
                        "2019-01-01T00:00:00.000Z".to_string(),
                    ),
                    (
                        "param_filter_3_filter_test_8_gte_value".to_string(),
                        "2020-01-01T00:00:00.000Z".to_string(),
                    ),
                    (
                        "param_filter_4_filter_test_1_not_gt_value".to_string(),
                        "30".to_string(),
                    ),
                    (
                        "param_filter_5_filter_test_3_range_value".to_string(),
                        "100".to_string(),
                    ),
                    (
                        "param_filter_6_filter_test_3_range_value".to_string(),
                        "300".to_string(),
                    ),
                    (
                        "param_filter_7_filter_test_4_not_in_value".to_string(),
                        "12".to_string(),
                    ),
                    (
                        "param_filter_8_filter_test_4_not_in_value".to_string(),
                        "23".to_string(),
                    ),
                    (
                        "param_filter_9_filter_test_4_not_in_value".to_string(),
                        "34".to_string(),
                    ),
                    (
                        "param_filter_10_filter_test_4_not_in_value".to_string(),
                        "45".to_string(),
                    ),
                    (
                        "param_filter_11_filter_test_4_not_in_value".to_string(),
                        "56".to_string(),
                    ),
                    (
                        "param_filter_12_filter_test_4_lte_value".to_string(),
                        "15".to_string(),
                    ),
                    (
                        "param_filter_13_filter_test_5_not_gte_value".to_string(),
                        "335".to_string(),
                    ),
                    (
                        "param_filter_14_filter_test_9_in_value".to_string(),
                        "first_value".to_string(),
                    ),
                    (
                        "param_filter_15_filter_test_9_in_value".to_string(),
                        "second_value".to_string(),
                    ),
                    (
                        "param_filter_16_filter_test_9_in_value".to_string(),
                        "third_value".to_string(),
                    ),
                ]
                .into_iter(),
            ),
        ),
    ];

    for (query, schema, sql, params) in cases {
        let ch_query =
            ClickhouseQuery::build(&validate_extend(query, &schema).unwrap(), table_name);

        assert_eq!(&ch_query.sql, sql);
        assert_eq!(ch_query.params, params);
    }
}

#[test]
fn test_sort_clickhouse_query() {
    let table_name = "table_1";
    let cases = vec![
        (
            Query::with_sort(
                vec![MetricOp::row_count()],
                vec![Sort {
                    field: "count".to_string(),
                    direction: Direction::Asc,
                    nulls: Nulls::Last,
                }],
            ),
            schema_1(),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "ORDER BY {sort_count_asc_nulls_last_field:Identifier} ",
                "ASC NULLS LAST\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    (
                        "param_sort_count_asc_nulls_last_field".to_string(),
                        "count".to_string(),
                    ),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_sort(
                vec![MetricOp::row_count()],
                vec![Sort {
                    field: "count".to_string(),
                    direction: Direction::Desc,
                    nulls: Nulls::Last,
                }],
            ),
            schema_1(),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "ORDER BY {sort_count_desc_nulls_last_field:Identifier} ",
                "DESC NULLS LAST\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    (
                        "param_sort_count_desc_nulls_last_field".to_string(),
                        "count".to_string(),
                    ),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_sort(
                vec![MetricOp::row_count()],
                vec![Sort {
                    field: "count".to_string(),
                    direction: Direction::Asc,
                    nulls: Nulls::First,
                }],
            ),
            schema_1(),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "ORDER BY {sort_count_asc_nulls_first_field:Identifier} ",
                "ASC NULLS FIRST\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    (
                        "param_sort_count_asc_nulls_first_field".to_string(),
                        "count".to_string(),
                    ),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_sort(
                vec![MetricOp::row_count()],
                vec![Sort {
                    field: "count".to_string(),
                    direction: Direction::Desc,
                    nulls: Nulls::First,
                }],
            ),
            schema_1(),
            concat!(
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "ORDER BY ",
                "{sort_count_desc_nulls_first_field:Identifier} DESC NULLS FIRST\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    (
                        "param_sort_count_desc_nulls_first_field".to_string(),
                        "count".to_string(),
                    ),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_sort(
                vec![
                    MetricOp::row_count(),
                    MetricOp::Avg {
                        field: "avg".to_string(),
                    },
                ],
                vec![
                    Sort {
                        field: "count".to_string(),
                        direction: Direction::Desc,
                        nulls: Nulls::First,
                    },
                    Sort {
                        field: "avg_avg".to_string(),
                        direction: Direction::Asc,
                        nulls: Nulls::Last,
                    },
                ],
            ),
            Schema::with_fields(&[("avg", DataType::Number)]),
            concat!(
                "SELECT count() AS \"count\",",
                "avg({field_avg:Identifier}) AS \"avg_avg\"\n",
                "FROM {source_table_1:Identifier}\n",
                "ORDER BY ",
                "{sort_count_desc_nulls_first_field:Identifier} DESC NULLS FIRST,",
                "{sort_avg_avg_asc_nulls_last_field:Identifier} ASC NULLS LAST\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    (
                        "param_sort_count_desc_nulls_first_field".to_string(),
                        "count".to_string(),
                    ),
                    ("param_field_avg".to_string(), "avg".to_string()),
                    (
                        "param_sort_avg_avg_asc_nulls_last_field".to_string(),
                        "avg_avg".to_string(),
                    ),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_sort(
                vec![
                    MetricOp::row_count(),
                    MetricOp::Sum {
                        fields: vec!["sum".to_string()],
                    },
                    MetricOp::Avg {
                        field: "avg".to_string(),
                    },
                    MetricOp::distinct_count(vec!["cd1".to_string(), "cd2".to_string()]),
                ],
                vec![
                    Sort {
                        field: "count".to_string(),
                        direction: Direction::Desc,
                        nulls: Nulls::First,
                    },
                    Sort {
                        field: "sum_sum".to_string(),
                        direction: Direction::Asc,
                        nulls: Nulls::First,
                    },
                    Sort {
                        field: "avg_avg".to_string(),
                        direction: Direction::Desc,
                        nulls: Nulls::Last,
                    },
                    Sort {
                        field: "count_distinct_cd1_cd2".to_string(),
                        direction: Direction::Asc,
                        nulls: Nulls::Last,
                    },
                ],
            ),
            Schema::with_fields(&[
                ("sum", DataType::Number),
                ("avg", DataType::Number),
                ("cd1", DataType::Number),
                ("cd2", DataType::Number),
            ]),
            concat!(
                "SELECT count() AS \"count\",",
                "sum({field_sum:Identifier}) AS \"sum_sum\",",
                "avg({field_avg:Identifier}) AS \"avg_avg\",",
                "count(distinct {field_cd1:Identifier},{field_cd2:Identifier})",
                " AS \"count_distinct_cd1_cd2\"\n",
                "FROM {source_table_1:Identifier}\n",
                "ORDER BY ",
                "{sort_count_desc_nulls_first_field:Identifier} DESC NULLS FIRST,",
                "{sort_sum_sum_asc_nulls_first_field:Identifier} ASC NULLS FIRST,",
                "{sort_avg_avg_desc_nulls_last_field:Identifier} DESC NULLS LAST,",
                "{sort_count_distinct_cd1_cd2_asc_nulls_last_field:Identifier} ",
                "ASC NULLS LAST\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    ("param_field_sum".to_string(), "sum".to_string()),
                    ("param_field_avg".to_string(), "avg".to_string()),
                    ("param_field_cd1".to_string(), "cd1".to_string()),
                    ("param_field_cd2".to_string(), "cd2".to_string()),
                    (
                        "param_sort_count_desc_nulls_first_field".to_string(),
                        "count".to_string(),
                    ),
                    (
                        "param_sort_sum_sum_asc_nulls_first_field".to_string(),
                        "sum_sum".to_string(),
                    ),
                    (
                        "param_sort_avg_avg_desc_nulls_last_field".to_string(),
                        "avg_avg".to_string(),
                    ),
                    (
                        "param_sort_count_distinct_cd1_cd2_asc_nulls_last_field".to_string(),
                        "count_distinct_cd1_cd2".to_string(),
                    ),
                ]
                .into_iter(),
            ),
        ),
    ];

    for (query, schema, sql, params) in cases {
        let ch_query =
            ClickhouseQuery::build(&validate_extend(query, &schema).unwrap(), table_name);

        assert_eq!(&ch_query.sql, sql);
        assert_eq!(ch_query.params, params);
    }
}

#[test]
fn test_limit_clickhouse_query() {
    let table_name = "table_1";
    let schema = schema_1();
    let query = Query::with_limit(vec![MetricOp::row_count()], 111);

    let sql = concat!(
        "SELECT count() AS \"count\"\n",
        "FROM {source_table_1:Identifier}\n",
        "LIMIT {limit_value:UInt32}\n",
        "FORMAT JSON"
    );

    let params = HashMap::<String, String>::from_iter(
        vec![
            ("param_source_table_1".to_string(), table_name.to_string()),
            ("param_limit_value".to_string(), "111".to_string()),
        ]
        .into_iter(),
    );

    let ch_query = ClickhouseQuery::build(&validate_extend(query, &schema).unwrap(), table_name);

    assert_eq!(ch_query.sql, sql);
    assert_eq!(ch_query.params, params);
}

#[test]
fn test_source_clickhouse_query() {
    let table_name = "table_1";
    let cases = vec![
        (
            Query::with_source(
                vec![MetricOp::row_count()],
                Query::with_metric_ops(vec![MetricOp::row_count()]),
            ),
            concat!(
                "WITH\n",
                "subquery_0 AS (\n",
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                ")\n",
                "SELECT count() AS \"count\"\n",
                "FROM {source_subquery_0:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    (
                        "param_source_subquery_0".to_string(),
                        "subquery_0".to_string(),
                    ),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_source(
                vec![MetricOp::row_count()],
                Query::with_source(
                    vec![MetricOp::row_count()],
                    Query::with_metric_ops(vec![MetricOp::row_count()]),
                ),
            ),
            concat!(
                "WITH\n",
                "subquery_0 AS (\n",
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "),\n",
                "subquery_1 AS (\n",
                "SELECT count() AS \"count\"\n",
                "FROM {source_subquery_0:Identifier}\n",
                ")\n",
                "SELECT count() AS \"count\"\n",
                "FROM {source_subquery_1:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    (
                        "param_source_subquery_0".to_string(),
                        "subquery_0".to_string(),
                    ),
                    (
                        "param_source_subquery_1".to_string(),
                        "subquery_1".to_string(),
                    ),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_source(
                vec![MetricOp::row_count()],
                Query::with_source(
                    vec![MetricOp::row_count()],
                    Query::with_source(
                        vec![MetricOp::row_count()],
                        Query::with_metric_ops(vec![MetricOp::row_count()]),
                    ),
                ),
            ),
            concat!(
                "WITH\n",
                "subquery_0 AS (\n",
                "SELECT count() AS \"count\"\n",
                "FROM {source_table_1:Identifier}\n",
                "),\n",
                "subquery_1 AS (\n",
                "SELECT count() AS \"count\"\n",
                "FROM {source_subquery_0:Identifier}\n",
                "),\n",
                "subquery_2 AS (\n",
                "SELECT count() AS \"count\"\n",
                "FROM {source_subquery_1:Identifier}\n",
                ")\n",
                "SELECT count() AS \"count\"\n",
                "FROM {source_subquery_2:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_source_table_1".to_string(), table_name.to_string()),
                    (
                        "param_source_subquery_0".to_string(),
                        "subquery_0".to_string(),
                    ),
                    (
                        "param_source_subquery_1".to_string(),
                        "subquery_1".to_string(),
                    ),
                    (
                        "param_source_subquery_2".to_string(),
                        "subquery_2".to_string(),
                    ),
                ]
                .into_iter(),
            ),
        ),
    ];

    let schema = schema_1();

    for (query, sql, params) in cases {
        let ch_query =
            ClickhouseQuery::build(&validate_extend(query, &schema).unwrap(), table_name);

        assert_eq!(&ch_query.sql, sql);
        assert_eq!(ch_query.params, params);
    }
}

#[test]
fn test_columns_clickhouse_query() {
    let table_name = "table_1";
    let cases = vec![
        (
            Query::with_columns(
                vec![
                    Metric {
                        name: None,
                        op: MetricOp::row_count(),
                        filters: vec![],
                    },
                    Metric {
                        name: None,
                        op: MetricOp::Sum {
                            fields: vec!["sum_field".to_string()],
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("custom_avg_name".to_string()),
                        op: MetricOp::Avg {
                            field: "avg_field".to_string(),
                        },
                        filters: vec![],
                    },
                ],
                vec![
                    Drilldown {
                        name: None,
                        field: "field_1".to_string(),
                    },
                    Drilldown {
                        name: Some("custom_drilldown_name".to_string()),
                        field: "field_2".to_string(),
                    },
                ],
                vec![
                    "sum_sum_field",
                    "custom_drilldown_name",
                    "custom_avg_name",
                    "count",
                    "field_1",
                ]
                .iter()
                .map(ToString::to_string)
                .collect(),
            ),
            Schema::with_fields(&[
                ("sum_field", DataType::Number),
                ("avg_field", DataType::Number),
                ("field_1", DataType::Text),
                ("field_2", DataType::Text),
            ]),
            concat!(
                "SELECT ",
                "sum({field_sum_field:Identifier}) AS \"sum_sum_field\",",
                "{field_field_2:Identifier} AS \"custom_drilldown_name\",",
                "avg({field_avg_field:Identifier}) AS \"custom_avg_name\",",
                "count() AS \"count\",",
                "{field_field_1:Identifier} AS \"field_1\"\n",
                "FROM {source_table_1:Identifier}\n",
                "GROUP BY {field_field_1:Identifier},",
                "{field_field_2:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::<String, String>::from_iter(
                vec![
                    ("param_field_sum_field".to_string(), "sum_field".to_string()),
                    ("param_field_field_2".to_string(), "field_2".to_string()),
                    ("param_field_avg_field".to_string(), "avg_field".to_string()),
                    ("param_field_field_1".to_string(), "field_1".to_string()),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_columns(
                vec![
                    Metric {
                        name: Some("ordered_metric_1".to_string()),
                        op: MetricOp::row_count(),
                        filters: vec![],
                    },
                    Metric {
                        name: Some("ordered_metric_2".to_string()),
                        op: MetricOp::row_count(),
                        filters: vec![],
                    },
                    Metric {
                        name: Some("unordered_metric_1".to_string()),
                        op: MetricOp::row_count(),
                        filters: vec![],
                    },
                    Metric {
                        name: Some("unordered_metric_2".to_string()),
                        op: MetricOp::row_count(),
                        filters: vec![],
                    },
                ],
                vec![
                    Drilldown {
                        name: Some("ordered_drilldown_1".to_string()),
                        field: "field_1".to_string(),
                    },
                    Drilldown {
                        name: Some("ordered_drilldown_2".to_string()),
                        field: "field_2".to_string(),
                    },
                    Drilldown {
                        name: Some("unordered_drilldown_1".to_string()),
                        field: "field_3".to_string(),
                    },
                    Drilldown {
                        name: Some("unordered_drilldown_2".to_string()),
                        field: "field_4".to_string(),
                    },
                ],
                vec![
                    "ordered_metric_2",
                    "ordered_drilldown_2",
                    "ordered_metric_1",
                    "ordered_drilldown_1",
                ]
                .iter()
                .map(ToString::to_string)
                .collect(),
            ),
            Schema::with_fields(&[
                ("field_1", DataType::Text),
                ("field_2", DataType::Text),
                ("field_3", DataType::Text),
                ("field_4", DataType::Text),
            ]),
            concat!(
                "SELECT count() AS \"ordered_metric_2\",",
                "{field_field_2:Identifier} AS \"ordered_drilldown_2\",",
                "count() AS \"ordered_metric_1\",",
                "{field_field_1:Identifier} AS \"ordered_drilldown_1\",",
                "{field_field_3:Identifier} AS \"unordered_drilldown_1\",",
                "{field_field_4:Identifier} AS \"unordered_drilldown_2\",",
                "count() AS \"unordered_metric_1\",",
                "count() AS \"unordered_metric_2\"\n",
                "FROM {source_table_1:Identifier}\n",
                "GROUP BY {field_field_1:Identifier},{field_field_2:Identifier},",
                "{field_field_3:Identifier},{field_field_4:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_field_1".to_string(), "field_1".to_string()),
                    ("param_field_field_2".to_string(), "field_2".to_string()),
                    ("param_field_field_3".to_string(), "field_3".to_string()),
                    ("param_field_field_4".to_string(), "field_4".to_string()),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
        (
            Query::with_columns(
                vec![
                    Metric {
                        name: Some("metric_1".to_string()),
                        op: MetricOp::row_count(),
                        filters: vec![],
                    },
                    Metric {
                        name: Some("metric_2".to_string()),
                        op: MetricOp::row_count(),
                        filters: vec![],
                    },
                ],
                vec![Drilldown {
                    name: Some("drilldown_1".to_string()),
                    field: "field_1".to_string(),
                }],
                vec!["metric_2", "drilldown_1", "metric_1"]
                    .iter()
                    .map(ToString::to_string)
                    .collect(),
            ),
            Schema::with_fields(&[("field_1", DataType::Text)]),
            concat!(
                "SELECT count() AS \"metric_2\",",
                "{field_field_1:Identifier} AS \"drilldown_1\",",
                "count() AS \"metric_1\"\n",
                "FROM {source_table_1:Identifier}\n",
                "GROUP BY {field_field_1:Identifier}\n",
                "FORMAT JSON"
            ),
            HashMap::from_iter(
                vec![
                    ("param_field_field_1".to_string(), "field_1".to_string()),
                    ("param_source_table_1".to_string(), table_name.to_string()),
                ]
                .into_iter(),
            ),
        ),
    ];

    for (query, schema, sql, params) in cases {
        let ch_query =
            ClickhouseQuery::build(&validate_extend(query, &schema).unwrap(), table_name);

        assert_eq!(&ch_query.sql, sql);
        assert_eq!(ch_query.params, params);
    }
}
