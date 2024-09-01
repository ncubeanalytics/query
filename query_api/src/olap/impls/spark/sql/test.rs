use super::*;

use lib::{
    query::{
        Direction, Drilldown, Filter, FilterKind, FilterValue, Metric, MetricOp, Nulls, Query, Sort,
    },
    schema::DataType,
    validate::{validate_extend, ExtendedQueries},
};

use pretty_assertions::assert_eq;

use lib::schema::Schema;

#[test]
#[should_panic]
fn test_empty_queries_panics() {
    // It is a programmer error to try to build a Spark SQL query with no
    // extended queries.
    let builder = Builder::new();

    builder.build(&ExtendedQueries { queries: vec![] }, "test");
}

#[test]
fn test_select_drilldown() {
    let cases = [
        (vec![Drilldown::with_field("dd")], "dd AS dd"),
        (
            vec![
                Drilldown::with_name("dd1_name", "dd1_field"),
                Drilldown::with_field("dd2"),
            ],
            "dd1_field AS dd1_name,dd2 AS dd2",
        ),
    ];

    for (drilldowns, sql) in cases {
        let mut builder = Builder::new();
        builder.add_select_drilldowns(&drilldowns, true);

        assert_eq!(builder.sql, sql);
    }
}

#[test]
fn test_add_metric_no_filters() {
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
fn test_add_metric_with_filters() {
    let cases = [
        (
            Metric {
                name: Some("sum_metric".to_string()),
                op: MetricOp::Sum {
                    fields: vec!["field_1".to_string(), "field_2".to_string()],
                },
                filters: vec![Filter {
                    field: Some("eq_field".to_string()),
                    kind: FilterKind::Equal(FilterValue::Null),
                    negate: true,
                }],
            },
            "SUM(CASE WHEN eq_field IS NOT NULL THEN field_1+field_2 END) AS sum_metric",
        ),
        (
            Metric {
                name: Some("avg_metric".to_string()),
                op: MetricOp::Avg {
                    field: "field".to_string(),
                },
                filters: vec![Filter {
                    field: Some("range_field".to_string()),
                    kind: FilterKind::Range([FilterValue::Number(1.2), FilterValue::Number(3.3)]),
                    negate: false,
                }],
            },
            "AVG(CASE WHEN range_field BETWEEN 1.2 AND 3.3 THEN field END) AS avg_metric",
        ),
        (
            Metric {
                name: Some("count_metric".to_string()),
                op: MetricOp::Count {
                    approximate: false,
                    distinct_on: vec![],
                },
                filters: vec![Filter {
                    field: Some("in_field".to_string()),
                    kind: FilterKind::In(vec![FilterValue::Null, FilterValue::Number(20.)]),
                    negate: false,
                }],
            },
            "COUNT(CASE WHEN (in_field IN(20) OR in_field IS NULL) THEN 1 END) AS count_metric",
        ),
        (
            Metric {
                name: Some("quantile_metric".to_string()),
                op: MetricOp::Quantile {
                    field: "field".to_string(),
                    fraction: 0.2,
                },
                filters: vec![
                    Filter {
                        field: None,
                        negate: true,
                        kind: FilterKind::Or(vec![
                            Filter {
                                field: Some("lt_field".to_string()),
                                kind: FilterKind::Lt(FilterValue::Number(20.3)),
                                negate: true,
                            },
                            Filter {
                                field: Some("gt_field".to_string()),
                                kind: FilterKind::Gt(FilterValue::Number(21.)),
                                negate: false,
                            },
                        ]),
                    },
                    Filter {
                        field: Some("contains_field".to_string()),
                        kind: FilterKind::Contains("testing".to_string()),
                        negate: true,
                    },
                    Filter {
                        field: None,
                        negate: false,
                        kind: FilterKind::And(vec![
                            Filter {
                                field: Some("lte_field".to_string()),
                                kind: FilterKind::Lte(FilterValue::Number(8.3)),
                                negate: false,
                            },
                            Filter {
                                field: Some("gte_field".to_string()),
                                kind: FilterKind::Gte(FilterValue::Number(89.32)),
                                negate: false,
                            },
                        ]),
                    },
                    Filter {
                        field: Some("sw_field".to_string()),
                        kind: FilterKind::StartsWith("test".to_string()),
                        negate: false,
                    },
                ],
            },
            "PERCENTILE(CASE WHEN \
                NOT(\
                    NOT lt_field<20.3 OR \
                    gt_field>21\
                ) AND \
                contains_field NOT ILIKE \"%testing%\" AND \
                (\
                    lte_field<=8.3 AND \
                    gte_field>=89.32\
                ) AND \
                sw_field ILIKE \"test%\" \
            THEN field END,0.2) AS quantile_metric",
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
    builder.add_metrics(&metrics, true);

    assert_eq!(builder.sql, sql);
}

#[test]
fn test_add_metrics_with_filters() {
    let metrics = [
        Metric {
            name: Some("avg_metric".to_string()),
            op: MetricOp::Avg {
                field: "avg_field".to_string(),
            },
            filters: vec![Filter {
                field: Some("lt_field".to_string()),
                kind: FilterKind::Lt(FilterValue::Number(50.)),
                negate: false,
            }],
        },
        Metric {
            name: Some("sum_metric".to_string()),
            op: MetricOp::Sum {
                fields: vec!["sum_field".to_string()],
            },
            filters: vec![Filter {
                field: Some("lte_field".to_string()),
                kind: FilterKind::Lte(FilterValue::Number(89.)),
                negate: false,
            }],
        },
        Metric::with_op(MetricOp::Max {
            field: "max_field".to_string(),
        }),
        Metric {
            name: Some("count_metric".to_string()),
            op: MetricOp::Count {
                approximate: false,
                distinct_on: vec!["distinct_field".to_string()],
            },
            filters: vec![Filter {
                field: Some("range_field".to_string()),
                kind: FilterKind::Range([FilterValue::Number(20.), FilterValue::Number(30.)]),
                negate: false,
            }],
        },
    ];

    let sql = concat!(
        "AVG(CASE WHEN lt_field<50 THEN avg_field END) AS avg_metric,",
        "SUM(CASE WHEN lte_field<=89 THEN sum_field END) AS sum_metric,",
        "MAX(max_field) AS max_max_field,",
        "COUNT(DISTINCT CASE WHEN range_field BETWEEN 20 AND 30 THEN (distinct_field) END) ",
        "AS count_metric",
    );

    let mut builder = Builder::new();
    builder.add_metrics(&metrics, true);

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

    let sql =
        "MAX(max_field) AS max_max_field,dd2 AS dd2,dd1 AS dd1,SUM(sum_1+sum_2) AS sum_sum_1_sum_2";

    let mut builder = Builder::new();
    builder.add_select_columns(&query, true);

    assert_eq!(builder.sql, sql);
}

#[test]
fn test_filters() {
    let cases = [
        // Equal.
        (
            Filter {
                field: Some("equal_field".to_string()),
                kind: FilterKind::Equal(FilterValue::Null),
                negate: false,
            },
            "equal_field IS NULL",
        ),
        (
            Filter {
                field: Some("equal_field".to_string()),
                kind: FilterKind::Equal(FilterValue::Null),
                negate: true,
            },
            "equal_field IS NOT NULL",
        ),
        (
            Filter {
                field: Some("equal_field".to_string()),
                kind: FilterKind::Equal(FilterValue::Text("equal_value".to_string())),
                negate: false,
            },
            "equal_field=\"equal_value\"",
        ),
        (
            Filter {
                field: Some("equal_field".to_string()),
                kind: FilterKind::Equal(FilterValue::Number(5.45)),
                negate: true,
            },
            "equal_field!=5.45",
        ),
        (
            Filter {
                field: Some("equal_field".to_string()),
                kind: FilterKind::Equal(FilterValue::Boolean(true)),
                negate: false,
            },
            "equal_field=true",
        ),
        // In.
        (
            Filter {
                field: Some("in_field".to_string()),
                kind: FilterKind::In(vec![FilterValue::Number(11.23), FilterValue::Number(46.0)]),
                negate: false,
            },
            "in_field IN(11.23,46)",
        ),
        (
            Filter {
                field: Some("in_field".to_string()),
                kind: FilterKind::In(vec![FilterValue::Null, FilterValue::Number(11.23)]),
                negate: false,
            },
            "(in_field IN(11.23) OR in_field IS NULL)",
        ),
        (
            Filter {
                field: Some("in_field".to_string()),
                kind: FilterKind::In(vec![FilterValue::Number(11.23)]),
                negate: true,
            },
            "(NOT in_field IN(11.23) OR in_field IS NULL)",
        ),
        (
            Filter {
                field: Some("in_field".to_string()),
                kind: FilterKind::In(vec![
                    FilterValue::Number(11.23),
                    FilterValue::Null,
                    FilterValue::Number(56.78),
                ]),
                negate: true,
            },
            "NOT(in_field IN(11.23,56.78) OR in_field IS NULL)",
        ),
        (
            Filter {
                field: Some("in_field".to_string()),
                kind: FilterKind::In(vec![FilterValue::Null, FilterValue::Null]),
                negate: false,
            },
            "in_field IS NULL",
        ),
        (
            Filter {
                field: Some("in_field".to_string()),
                kind: FilterKind::In(vec![FilterValue::Null, FilterValue::Null]),
                negate: true,
            },
            "in_field IS NOT NULL",
        ),
        // Comparators.
        (
            Filter {
                field: Some("lt_field".to_string()),
                kind: FilterKind::Lt(FilterValue::Text("value".to_string())),
                negate: false,
            },
            "lt_field<\"value\"",
        ),
        (
            Filter {
                field: Some("lt_field".to_string()),
                kind: FilterKind::Lt(FilterValue::Text("value".to_string())),
                negate: true,
            },
            "NOT lt_field<\"value\"",
        ),
        (
            Filter {
                field: Some("lte_field".to_string()),
                kind: FilterKind::Lte(FilterValue::Number(56.65)),
                negate: false,
            },
            "lte_field<=56.65",
        ),
        (
            Filter {
                field: Some("lte_field".to_string()),
                kind: FilterKind::Lte(FilterValue::Number(56.65)),
                negate: true,
            },
            "NOT lte_field<=56.65",
        ),
        (
            Filter {
                field: Some("gt_field".to_string()),
                kind: FilterKind::Gt(FilterValue::Number(444.)),
                negate: false,
            },
            "gt_field>444",
        ),
        (
            Filter {
                field: Some("gt_field".to_string()),
                kind: FilterKind::Gt(FilterValue::Number(444.)),
                negate: true,
            },
            "NOT gt_field>444",
        ),
        (
            Filter {
                field: Some("gte_field".to_string()),
                kind: FilterKind::Gte(FilterValue::Number(123.321)),
                negate: false,
            },
            "gte_field>=123.321",
        ),
        (
            Filter {
                field: Some("gte_field".to_string()),
                kind: FilterKind::Gte(FilterValue::Number(123.321)),
                negate: true,
            },
            "NOT gte_field>=123.321",
        ),
        // Range.
        (
            Filter {
                field: Some("range_field".to_string()),
                kind: FilterKind::Range([FilterValue::Number(20.), FilterValue::Number(31.1)]),
                negate: false,
            },
            "range_field BETWEEN 20 AND 31.1",
        ),
        (
            Filter {
                field: Some("range_field".to_string()),
                kind: FilterKind::Range([FilterValue::Number(20.), FilterValue::Number(31.1)]),
                negate: true,
            },
            "range_field NOT BETWEEN 20 AND 31.1",
        ),
        // Text patterns.
        (
            Filter {
                field: Some("sw_field".to_string()),
                kind: FilterKind::StartsWith("pat".to_string()),
                negate: false,
            },
            "sw_field ILIKE \"pat%\"",
        ),
        (
            Filter {
                field: Some("sw_field".to_string()),
                kind: FilterKind::StartsWith("pat".to_string()),
                negate: true,
            },
            "sw_field NOT ILIKE \"pat%\"",
        ),
        (
            Filter {
                field: Some("contain_field".to_string()),
                kind: FilterKind::Contains("pat".to_string()),
                negate: false,
            },
            "contain_field ILIKE \"%pat%\"",
        ),
        (
            Filter {
                field: Some("contain_field".to_string()),
                kind: FilterKind::Contains("pat".to_string()),
                negate: true,
            },
            "contain_field NOT ILIKE \"%pat%\"",
        ),
        // Combinators.
        (
            Filter {
                field: None,
                kind: FilterKind::And(vec![
                    Filter {
                        field: Some("equal_field".to_string()),
                        kind: FilterKind::Equal(FilterValue::Null),
                        negate: true,
                    },
                    Filter {
                        field: Some("lte_field".to_string()),
                        kind: FilterKind::Lte(FilterValue::Number(1.)),
                        negate: false,
                    },
                ]),
                negate: false,
            },
            "(equal_field IS NOT NULL AND lte_field<=1)",
        ),
        (
            Filter {
                field: None,
                kind: FilterKind::And(vec![
                    Filter {
                        field: Some("equal_field".to_string()),
                        kind: FilterKind::Equal(FilterValue::Null),
                        negate: true,
                    },
                    Filter {
                        field: Some("lte_field".to_string()),
                        kind: FilterKind::Lte(FilterValue::Number(1.)),
                        negate: false,
                    },
                ]),
                negate: true,
            },
            "NOT(equal_field IS NOT NULL AND lte_field<=1)",
        ),
        (
            Filter {
                field: None,
                kind: FilterKind::Or(vec![
                    Filter {
                        field: Some("equal_field".to_string()),
                        kind: FilterKind::Equal(FilterValue::Null),
                        negate: true,
                    },
                    Filter {
                        field: Some("lte_field".to_string()),
                        kind: FilterKind::Lte(FilterValue::Number(1.)),
                        negate: false,
                    },
                ]),
                negate: false,
            },
            "(equal_field IS NOT NULL OR lte_field<=1)",
        ),
        (
            Filter {
                field: None,
                kind: FilterKind::Or(vec![
                    Filter {
                        field: Some("equal_field".to_string()),
                        kind: FilterKind::Equal(FilterValue::Null),
                        negate: true,
                    },
                    Filter {
                        field: Some("lte_field".to_string()),
                        kind: FilterKind::Lte(FilterValue::Number(1.)),
                        negate: false,
                    },
                ]),
                negate: true,
            },
            "NOT(equal_field IS NOT NULL OR lte_field<=1)",
        ),
        // Everything.
        (
            Filter {
                field: None,
                kind: FilterKind::Or(vec![
                    Filter {
                        field: Some("equal_field".to_string()),
                        kind: FilterKind::Equal(FilterValue::Boolean(true)),
                        negate: true,
                    },
                    Filter {
                        field: None,
                        negate: true,
                        kind: FilterKind::And(vec![
                            Filter {
                                field: Some("lt_field".to_string()),
                                kind: FilterKind::Lt(FilterValue::Number(23.)),
                                negate: true,
                            },
                            Filter {
                                field: None,
                                negate: false,
                                kind: FilterKind::Or(vec![
                                    Filter {
                                        field: Some("gt_field".to_string()),
                                        kind: FilterKind::Gt(FilterValue::Number(2.)),
                                        negate: false,
                                    },
                                    Filter {
                                        field: Some("gte_field".to_string()),
                                        kind: FilterKind::Gte(FilterValue::Number(3.)),
                                        negate: true,
                                    },
                                ]),
                            },
                            Filter {
                                field: None,
                                negate: false,
                                kind: FilterKind::And(vec![
                                    Filter {
                                        field: Some("range1_field".to_string()),
                                        kind: FilterKind::Range([
                                            FilterValue::Text("start".to_string()),
                                            FilterValue::Text("end".to_string()),
                                        ]),
                                        negate: true,
                                    },
                                    Filter {
                                        field: Some("range2_field".to_string()),
                                        kind: FilterKind::Range([
                                            FilterValue::Number(1.),
                                            FilterValue::Number(2.),
                                        ]),
                                        negate: false,
                                    },
                                ]),
                            },
                            Filter {
                                field: Some("lte_field".to_string()),
                                kind: FilterKind::Lte(FilterValue::Number(45.)),
                                negate: false,
                            },
                        ]),
                    },
                    Filter {
                        field: Some("in_field".to_string()),
                        kind: FilterKind::In(vec![
                            FilterValue::Number(1.),
                            FilterValue::Number(2.),
                        ]),
                        negate: true,
                    },
                    Filter {
                        field: None,
                        negate: true,
                        kind: FilterKind::Or(vec![
                            Filter {
                                field: Some("sw_field".to_string()),
                                kind: FilterKind::StartsWith("start".to_string()),
                                negate: true,
                            },
                            Filter {
                                field: Some("contains_field".to_string()),
                                kind: FilterKind::Contains("contain".to_string()),
                                negate: false,
                            },
                        ]),
                    },
                ]),
                negate: false,
            },
            "\
            (equal_field!=true OR \
            NOT(\
                NOT lt_field<23 AND \
                (\
                    gt_field>2 OR \
                    NOT gte_field>=3\
                ) AND \
                (\
                    range1_field NOT BETWEEN \"start\" AND \"end\" AND \
                    range2_field BETWEEN 1 AND 2\
                ) AND \
                lte_field<=45\
            ) OR \
            (NOT in_field IN(1,2) OR in_field IS NULL) OR \
            NOT(sw_field NOT ILIKE \"start%\" OR contains_field ILIKE \"%contain%\"))\
            ",
        ),
    ];

    for (filter, sql) in cases {
        let mut builder = Builder::new();
        builder.add_filter(&filter);

        assert_eq!(builder.sql, sql);
    }
}

#[test]
fn test_add_group_by() {
    let cases = [
        (vec![], ""),
        (vec![Drilldown::with_field("field_1")], "\nGROUP BY field_1"),
        (
            vec![
                Drilldown::with_field("field_1"),
                Drilldown::with_field("field_2"),
                Drilldown::with_field("field_3"),
            ],
            "\nGROUP BY field_1,field_2,field_3",
        ),
    ];

    for (drilldowns, sql) in cases {
        let mut builder = Builder::new();
        builder.add_group_by(&Query::with_drilldown(vec![], drilldowns));

        assert_eq!(builder.sql, sql);
    }
}

#[test]
fn test_add_order_by() {
    let cases = [
        (vec![], ""),
        (
            vec![Sort {
                field: "sort_field".to_string(),
                direction: Direction::Asc,
                nulls: Nulls::Last,
            }],
            "\nORDER BY sort_field ASC NULLS LAST",
        ),
        (
            vec![
                Sort {
                    field: "field_1".to_string(),
                    direction: Direction::Asc,
                    nulls: Nulls::Last,
                },
                Sort {
                    field: "field_2".to_string(),
                    direction: Direction::Asc,
                    nulls: Nulls::First,
                },
                Sort {
                    field: "field_3".to_string(),
                    direction: Direction::Desc,
                    nulls: Nulls::Last,
                },
                Sort {
                    field: "field_4".to_string(),
                    direction: Direction::Desc,
                    nulls: Nulls::First,
                },
            ],
            concat!(
                "\nORDER BY ",
                "field_1 ASC NULLS LAST,",
                "field_2 ASC NULLS FIRST,",
                "field_3 DESC NULLS LAST,",
                "field_4 DESC NULLS FIRST",
            ),
        ),
    ];

    for (sorts, sql) in cases {
        let mut builder = Builder::new();
        builder.add_order_by(&sorts);

        assert_eq!(builder.sql, sql);
    }
}

#[test]
fn test_full_query() {
    let table_name = "table";

    let cases = [
        (
            Schema::with_fields(&[("field", DataType::Number)]),
            Query::with_metric_ops(vec![MetricOp::Max {
                field: "field".to_string(),
            }]),
            SQLQuery {
                query: "SELECT MAX(field) AS max_field\nFROM table".to_string(),
                totals_column: None,
            },
        ),
        (
            Schema::with_fields(&[("field", DataType::Number)]),
            Query::with_filters(
                vec![MetricOp::Min {
                    field: "field".to_string(),
                }],
                vec![Filter {
                    field: Some("field".to_string()),
                    kind: FilterKind::Gt(FilterValue::Number(21.)),
                    negate: true,
                }],
            ),
            SQLQuery {
                query: concat!(
                    "SELECT MIN(field) AS min_field\n",
                    "FROM table\n",
                    "WHERE NOT field>21"
                )
                .to_string(),
                totals_column: None,
            },
        ),
        (
            Schema::with_fields(&[
                ("sum_field", DataType::Number),
                ("count_field", DataType::Boolean),
                ("dd1", DataType::Text),
                ("dd2", DataType::Timestamp),
            ]),
            Query::with_columns(
                vec![
                    Metric::with_op(MetricOp::Sum {
                        fields: vec!["sum_field".to_string()],
                    }),
                    Metric::with_op(MetricOp::Count {
                        approximate: false,
                        distinct_on: vec!["count_field".to_string()],
                    }),
                ],
                vec![Drilldown::with_field("dd1"), Drilldown::with_field("dd2")],
                vec!["count_distinct_count_field".to_string(), "dd2".to_string()],
            ),
            SQLQuery {
                query: concat!(
                    "SELECT ",
                    "COUNT(DISTINCT (count_field)) AS count_distinct_count_field,",
                    "dd2 AS dd2,",
                    "dd1 AS dd1,",
                    "SUM(sum_field) AS sum_sum_field\n",
                    "FROM table\n",
                    "GROUP BY dd1,dd2"
                )
                .to_string(),
                totals_column: None,
            },
        ),
        (
            Schema::with_fields(&[("field", DataType::Number)]),
            Query::with_sort(
                vec![MetricOp::Avg {
                    field: "field".to_string(),
                }],
                vec![Sort {
                    field: "avg_field".to_string(),
                    direction: Direction::Desc,
                    nulls: Nulls::First,
                }],
            ),
            SQLQuery {
                query: concat!(
                    "SELECT AVG(field) AS avg_field",
                    "\nFROM table",
                    "\nORDER BY avg_field DESC NULLS FIRST"
                )
                .to_string(),
                totals_column: None,
            },
        ),
        (
            Schema::with_fields(&[("field", DataType::Text)]),
            Query::with_limit(
                vec![MetricOp::Min {
                    field: "field".to_string(),
                }],
                78954,
            ),
            SQLQuery {
                query: "SELECT MIN(field) AS min_field\nFROM table\nLIMIT 78954".to_string(),
                totals_column: None,
            },
        ),
        (
            Schema::with_fields(&[("field", DataType::Number)]),
            Query::with_totals(
                vec![MetricOp::Avg {
                    field: "field".to_string(),
                }],
                vec![],
            ),
            SQLQuery {
                query: "SELECT AVG(field) AS avg_field\nFROM table".to_string(),
                totals_column: None,
            },
        ),
        (
            Schema::with_fields(&[
                ("avg_field", DataType::Number),
                ("dd_field", DataType::Text),
            ]),
            Query::with_totals(
                vec![MetricOp::Avg {
                    field: "avg_field".to_string(),
                }],
                vec![Drilldown::with_field("dd_field")],
            ),
            SQLQuery {
                query: concat!(
                    "SELECT GROUPING_ID(dd_field),dd_field AS dd_field,AVG(avg_field) ",
                    "AS avg_avg_field",
                    "\nFROM table",
                    "\nGROUP BY GROUPING SETS((dd_field),())",
                )
                .to_string(),
                totals_column: Some(TotalsColumn {
                    index: 0,
                    not_value: 0,
                }),
            },
        ),
        (
            Schema::with_fields(&[
                ("avg_field", DataType::Number),
                ("dd_field_1", DataType::Text),
                ("dd_field_2", DataType::Text),
            ]),
            Query::with_totals(
                vec![MetricOp::Avg {
                    field: "avg_field".to_string(),
                }],
                vec![
                    Drilldown::with_field("dd_field_1"),
                    Drilldown::with_field("dd_field_2"),
                ],
            ),
            SQLQuery {
                query: concat!(
                    "SELECT GROUPING_ID(dd_field_1,dd_field_2),",
                    "dd_field_1 AS dd_field_1,dd_field_2 AS dd_field_2,",
                    "AVG(avg_field) AS avg_avg_field",
                    "\nFROM table",
                    "\nGROUP BY GROUPING SETS((dd_field_1,dd_field_2),())",
                )
                .to_string(),
                totals_column: Some(TotalsColumn {
                    index: 0,
                    not_value: 0,
                }),
            },
        ),
        (
            Schema::with_fields(&[("number", DataType::Number), ("text", DataType::Text)]),
            Query::with_source(
                vec![MetricOp::Max {
                    field: "sum_avg_number_count_distinct_text".to_string(),
                }],
                Query::with_source(
                    vec![MetricOp::Sum {
                        fields: vec!["avg_number".to_string(), "count_distinct_text".to_string()],
                    }],
                    Query::with_metric_ops(vec![
                        MetricOp::Avg {
                            field: "number".to_string(),
                        },
                        MetricOp::Count {
                            approximate: false,
                            distinct_on: vec!["text".to_string()],
                        },
                    ]),
                ),
            ),
            SQLQuery {
                query: concat!(
                    "WITH subquery_0 AS(",
                    "SELECT AVG(number) AS avg_number,COUNT(DISTINCT (text)) ",
                    "AS count_distinct_text",
                    "\nFROM table),",
                    "subquery_1 AS(",
                    "SELECT SUM(avg_number+count_distinct_text) ",
                    "AS sum_avg_number_count_distinct_text",
                    "\nFROM subquery_0)",
                    "SELECT MAX(sum_avg_number_count_distinct_text) AS ",
                    "max_sum_avg_number_count_distinct_text",
                    "\nFROM subquery_1",
                )
                .to_string(),
                totals_column: None,
            },
        ),
        (
            Schema::with_fields(&[
                ("avg_field", DataType::Number),
                ("quantile_field", DataType::Timestamp),
                ("count_field_1", DataType::Number),
                ("count_field_2", DataType::Number),
                ("dd1", DataType::Text),
                ("dd2", DataType::Text),
                ("dd3", DataType::Text),
                ("eq_field", DataType::Text),
                ("contains_field", DataType::Text),
                ("in_field", DataType::Timestamp),
                ("range_field", DataType::Number),
            ]),
            Query {
                metrics: vec![
                    Metric {
                        name: Some("avg_metric".to_string()),
                        op: MetricOp::Avg {
                            field: "avg_field".to_string(),
                        },
                        filters: vec![Filter {
                            field: Some("avg_field".to_string()),
                            negate: true,
                            kind: FilterKind::Range([
                                FilterValue::Number(78.654),
                                FilterValue::Number(652.4),
                            ]),
                        }],
                    },
                    Metric {
                        name: Some("quantile_metric".to_string()),
                        op: MetricOp::Quantile {
                            field: "quantile_field".to_string(),
                            fraction: 1.,
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("count_distinct_metric".to_string()),
                        op: MetricOp::Count {
                            approximate: true,
                            distinct_on: vec![
                                "count_field_1".to_string(),
                                "count_field_2".to_string(),
                            ],
                        },
                        filters: vec![Filter {
                            field: None,
                            negate: true,
                            kind: FilterKind::Or(vec![
                                Filter {
                                    field: Some("count_field_1".to_string()),
                                    kind: FilterKind::Lt(FilterValue::Number(20.)),
                                    negate: true,
                                },
                                Filter {
                                    field: Some("count_field_2".to_string()),
                                    kind: FilterKind::Gt(FilterValue::Number(87.)),
                                    negate: false,
                                },
                            ]),
                        }],
                    },
                ],
                drilldown: vec![
                    Drilldown::with_name("dd1_dd", "dd1"),
                    Drilldown::with_field("dd2"),
                    Drilldown::with_field("dd3"),
                ],
                filters: vec![
                    Filter {
                        field: Some("eq_field".to_string()),
                        kind: FilterKind::Equal(FilterValue::Text("not_this".to_string())),
                        negate: true,
                    },
                    Filter {
                        field: None,
                        negate: true,
                        kind: FilterKind::Or(vec![
                            Filter {
                                field: Some("contains_field".to_string()),
                                kind: FilterKind::Contains("this".to_string()),
                                negate: false,
                            },
                            Filter {
                                field: Some("in_field".to_string()),
                                kind: FilterKind::In(vec![
                                    FilterValue::Text("2016-11-01T20:00:00Z".to_string()),
                                    FilterValue::Text("2026-06-21T00:00:00Z".to_string()),
                                ]),
                                negate: false,
                            },
                        ]),
                    },
                    Filter {
                        field: Some("range_field".to_string()),
                        kind: FilterKind::Range([
                            FilterValue::Number(80.),
                            FilterValue::Number(88.),
                        ]),
                        negate: false,
                    },
                ],
                columns: vec!["quantile_metric".to_string(), "dd3".to_string()],
                sort: vec![
                    Sort {
                        field: "dd2".to_string(),
                        direction: Direction::Desc,
                        nulls: Nulls::First,
                    },
                    Sort {
                        field: "quantile_metric".to_string(),
                        direction: Direction::Asc,
                        nulls: Nulls::Last,
                    },
                ],
                limit: Some(32),
                totals: true,
                source: None,
            },
            SQLQuery {
                query: concat!(
                    "SELECT ",
                    "GROUPING_ID(dd1,dd2,dd3),",
                    "PERCENTILE(quantile_field,1) AS quantile_metric,",
                    "dd3 AS dd3,",
                    "dd1 AS dd1_dd,",
                    "dd2 AS dd2,",
                    "AVG(CASE WHEN avg_field NOT BETWEEN 78.654 AND 652.4 THEN avg_field END) AS ",
                    "avg_metric,",
                    "APPROX_COUNT_DISTINCT(CASE WHEN NOT(NOT count_field_1<20 OR count_field_2>87)",
                    " THEN (count_field_1,count_field_2) END) AS count_distinct_metric",
                    "\nFROM table",
                    "\nWHERE ",
                    "eq_field!=\"not_this\" AND ",
                    "NOT(",
                    "contains_field ILIKE \"%this%\" OR ",
                    "in_field IN(\"2016-11-01T20:00:00Z\",\"2026-06-21T00:00:00Z\")",
                    ") AND ",
                    "range_field BETWEEN 80 AND 88",
                    "\nGROUP BY GROUPING SETS((dd1,dd2,dd3),())",
                    "\nORDER BY dd2 DESC NULLS FIRST,quantile_metric ASC NULLS LAST",
                    "\nLIMIT 32",
                )
                .to_string(),
                totals_column: Some(TotalsColumn {
                    index: 0,
                    not_value: 0,
                }),
            },
        ),
    ];

    for (schema, query, sql) in cases {
        let extended_queries = validate_extend(query, &schema).unwrap();
        let builder = Builder::new();

        let built_sql_query = builder.build(&extended_queries, table_name);

        assert_eq!(built_sql_query.query, sql.query);
        assert_eq!(built_sql_query.totals_column, sql.totals_column)
    }
}
