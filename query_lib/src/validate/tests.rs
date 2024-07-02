use super::*;

use crate::query::{Direction, Drilldown, Metric, Nulls};
use crate::test_util::*;

#[test]
fn test_filter_field_invalid_type() {
    let query = Query {
        metrics: vec![],
        drilldown: vec![Drilldown::with_field("number_field")],
        filters: vec![Filter {
            field: Some("number_field".to_string()),
            kind: FilterKind::StartsWith("a".to_owned()),
            negate: false,
        }],
        source: None,
        sort: vec![],
        columns: vec![],
        limit: None,
        totals: false,
    };
    let schema = Schema::with_fields(&[("number_field", DataType::Number)]);

    let validation_errs =
        validate_extend(query, &schema).expect_err("invalid query passed validation");

    assert_eq!(
        validation_errs,
        vec![ValidationError::filter_field_invalid_type(
            "startswith",
            "number_field",
            vec![DataType::Text],
            DataType::Number
        )]
    );
}

#[test]
fn test_invalid_query() {
    use ValidationError::*;

    let source_kind = SourceKind::Schema {
        key: "1".to_owned(),
    };

    let cases = vec![
        // totals in subquery
        (
            Query {
                source: Some(Box::new(Query {
                    totals: true,
                    ..Query::with_metric_ops(vec![MetricOp::Avg {
                        field: "test".to_string(),
                    }])
                })),
                ..Query::with_metric_ops(vec![MetricOp::Avg {
                    field: "test".to_string(),
                }])
            },
            Schema::with_fields(&[("test", DataType::Number)]),
            vec![SubqueryTotals],
        ),
        // no metrics
        (
            Query::with_metrics(vec![]),
            schema_1(),
            vec![NoMetricsOrDrilldown],
        ),
        // all other errors
        (
            Query {
                metrics: vec![
                    Metric {
                        name: Some("field_not_found".to_string()),
                        op: MetricOp::Avg {
                            field: "not_in_schema".to_string(),
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("invalid_sum_type".to_string()),
                        op: MetricOp::Sum {
                            fields: vec![
                                "text_field".to_string(),
                                "bool_field".to_string(),
                                "timestamp_field".to_string(),
                            ],
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("invalid_avg_type".to_string()),
                        op: MetricOp::Avg {
                            field: "bool_field".to_string(),
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("invalid_quantile_bool_type".to_string()),
                        op: MetricOp::Quantile {
                            field: "bool_field".to_string(),
                            fraction: 0.2,
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("invalid_quantile_text_type".to_string()),
                        op: MetricOp::Quantile {
                            field: "text_field".to_string(),
                            fraction: 0.2,
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("sum_no_fields".to_string()),
                        op: MetricOp::Sum { fields: vec![] },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("first_not_impl".to_string()),
                        op: MetricOp::First {
                            field: "test".to_string(),
                            sort: vec![],
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("last_not_impl".to_string()),
                        op: MetricOp::Last {
                            field: "test".to_string(),
                            sort: vec![],
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("nth_not_impl".to_string()),
                        op: MetricOp::Nth {
                            field: "test".to_string(),
                            sort: vec![],
                            position: 1,
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("array_agg_not_impl".to_string()),
                        op: MetricOp::ArrayAgg {
                            field: "test".to_string(),
                            sort: vec![],
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("string_agg_not_impl".to_string()),
                        op: MetricOp::StringAgg {
                            field: "test".to_string(),
                            sort: vec![],
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("quantile_lt_range".to_string()),
                        op: MetricOp::Quantile {
                            field: "number_field".to_string(),
                            fraction: -0.1,
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("quantile_gt_range".to_string()),
                        op: MetricOp::Quantile {
                            field: "number_field".to_string(),
                            fraction: 1.1,
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("metric_with_metric_duplicate".to_string()),
                        op: MetricOp::row_count(),
                        filters: vec![],
                    },
                    Metric {
                        name: Some("metric_with_metric_duplicate".to_string()),
                        op: MetricOp::row_count(),
                        filters: vec![],
                    },
                    Metric {
                        name: Some("metric_with_drilldown_duplicate".to_string()),
                        op: MetricOp::row_count(),
                        filters: vec![],
                    },
                    Metric {
                        name: Some("with_filter_errors".to_string()),
                        op: MetricOp::row_count(),
                        filters: vec![Filter {
                            field: Some("metric_filter_field_not_found".to_string()),
                            kind: FilterKind::Equal(1.into()),
                            negate: false,
                        }],
                    },
                    Metric {
                        name: Some("valid_for_duplicate_sort".to_string()),
                        op: MetricOp::row_count(),
                        filters: vec![],
                    },
                ],
                drilldown: vec![
                    Drilldown {
                        name: Some("field_not_found".to_string()),
                        field: "not_in_schema".to_string(),
                    },
                    Drilldown {
                        name: Some("metric_with_drilldown_duplicate".to_string()),
                        field: "text_field".to_string(),
                    },
                    Drilldown {
                        name: Some("drilldown_with_drilldown_duplicate".to_string()),
                        field: "bool_field".to_string(),
                    },
                    Drilldown {
                        name: Some("drilldown_with_drilldown_duplicate".to_string()),
                        field: "number_field".to_string(),
                    },
                    Drilldown {
                        name: Some("valid_for_duplicate_column".to_string()),
                        field: "timestamp_field".to_string(),
                    },
                ],
                filters: vec![
                    Filter {
                        field: Some("and_with_field".to_string()),
                        kind: FilterKind::And(vec![]),
                        negate: false,
                    },
                    Filter {
                        field: Some("or_with_field".to_string()),
                        kind: FilterKind::Or(vec![Filter {
                            field: Some("number_field".to_string()),
                            kind: FilterKind::Equal(1.into()),
                            negate: false,
                        }]),
                        negate: true,
                    },
                    Filter {
                        field: None,
                        kind: FilterKind::Equal(1.into()),
                        negate: false,
                    },
                    Filter {
                        field: None,
                        kind: FilterKind::In(vec![]),
                        negate: false,
                    },
                    Filter {
                        field: None,
                        kind: FilterKind::Lt(1.into()),
                        negate: false,
                    },
                    Filter {
                        field: None,
                        kind: FilterKind::Lte(1.into()),
                        negate: false,
                    },
                    Filter {
                        field: None,
                        kind: FilterKind::Gt(1.into()),
                        negate: false,
                    },
                    Filter {
                        field: None,
                        kind: FilterKind::Gte(1.into()),
                        negate: false,
                    },
                    Filter {
                        field: None,
                        kind: FilterKind::Range([1.into(), 2.into()]),
                        negate: true,
                    },
                    Filter {
                        field: Some("not_in_schema".to_string()),
                        kind: FilterKind::Lt(1.into()),
                        negate: false,
                    },
                    Filter {
                        field: Some("text_field".to_string()),
                        kind: FilterKind::Equal(1.into()),
                        negate: true,
                    },
                    Filter {
                        field: Some("bool_field".to_string()),
                        kind: FilterKind::Lt(1.into()),
                        negate: true,
                    },
                    Filter {
                        field: Some("number_field".to_string()),
                        kind: FilterKind::Lte(true.into()),
                        negate: false,
                    },
                    Filter {
                        field: Some("number_field".to_string()),
                        kind: FilterKind::Gte("2000a".into()),
                        negate: true,
                    },
                    Filter {
                        field: Some("timestamp_field".to_string()),
                        kind: FilterKind::Gt(1.into()),
                        negate: true,
                    },
                    Filter {
                        field: Some("number_field".to_string()),
                        kind: FilterKind::StartsWith("a".to_owned()),
                        negate: false,
                    },
                    Filter {
                        field: Some("bool_field".to_string()),
                        kind: FilterKind::Contains("ba".to_owned()),
                        negate: false,
                    },
                    Filter {
                        field: Some("timestamp_field".to_string()),
                        kind: FilterKind::Gte("invalid_timestamp".into()),
                        negate: true,
                    },
                ],
                columns: vec![
                    "not_in_drilldown_or_metrics".to_string(),
                    "valid_for_duplicate_column".to_string(),
                    "valid_for_duplicate_column".to_string(),
                ],
                sort: vec![
                    Sort {
                        field: "not_in_schema".to_string(),
                        direction: Direction::Asc,
                        nulls: Nulls::Last,
                    },
                    Sort {
                        field: "valid_for_duplicate_sort".to_string(),
                        direction: Direction::Asc,
                        nulls: Nulls::Last,
                    },
                    Sort {
                        field: "valid_for_duplicate_sort".to_string(),
                        direction: Direction::Asc,
                        nulls: Nulls::Last,
                    },
                ],
                limit: Some(0),
                totals: false,
                source: None,
            },
            Schema::with_fields(&[
                ("text_field", DataType::Text),
                ("bool_field", DataType::Boolean),
                ("number_field", DataType::Number),
                ("timestamp_field", DataType::Timestamp),
            ]),
            vec![
                ValidationError::metric_field_not_found(
                    "field_not_found",
                    "not_in_schema",
                    SourceKind::Schema {
                        key: "1".to_owned(),
                    },
                ),
                ValidationError::metric_field_invalid_type(
                    "invalid_sum_type",
                    "text_field",
                    vec![DataType::Number],
                    DataType::Text,
                ),
                ValidationError::metric_field_invalid_type(
                    "invalid_sum_type",
                    "bool_field",
                    vec![DataType::Number],
                    DataType::Boolean,
                ),
                ValidationError::metric_field_invalid_type(
                    "invalid_sum_type",
                    "timestamp_field",
                    vec![DataType::Number],
                    DataType::Timestamp,
                ),
                ValidationError::metric_field_invalid_type(
                    "invalid_avg_type",
                    "bool_field",
                    vec![DataType::Number],
                    DataType::Boolean,
                ),
                ValidationError::metric_field_invalid_type(
                    "invalid_quantile_bool_type",
                    "bool_field",
                    vec![DataType::Number, DataType::Timestamp],
                    DataType::Boolean,
                ),
                ValidationError::metric_field_invalid_type(
                    "invalid_quantile_text_type",
                    "text_field",
                    vec![DataType::Number, DataType::Timestamp],
                    DataType::Text,
                ),
                ValidationError::metric_no_fields("sum_no_fields"),
                ValidationError::metric_op_not_implemented("first_not_impl", "first"),
                ValidationError::metric_op_not_implemented("last_not_impl", "last"),
                ValidationError::metric_op_not_implemented("nth_not_impl", "nth"),
                ValidationError::metric_op_not_implemented("array_agg_not_impl", "array_agg"),
                ValidationError::metric_op_not_implemented("string_agg_not_impl", "string_agg"),
                ValidationError::quantile_range("quantile_lt_range", -0.1),
                ValidationError::quantile_range("quantile_gt_range", 1.1),
                ValidationError::duplicate_column("metric_with_metric_duplicate"),
                ValidationError::filter_field_not_found(
                    "equal",
                    "metric_filter_field_not_found",
                    source_kind.clone(),
                ),
                ValidationError::drilldown_field_not_found(
                    "field_not_found",
                    "not_in_schema",
                    source_kind.clone(),
                ),
                ValidationError::duplicate_column("metric_with_drilldown_duplicate"),
                ValidationError::duplicate_column("drilldown_with_drilldown_duplicate"),
                ValidationError::filter_combinator_field("and", "and_with_field"),
                ValidationError::filter_combinator_size("and"),
                ValidationError::filter_combinator_field("or", "or_with_field"),
                ValidationError::filter_combinator_size("or"),
                ValidationError::filter_missing_field("equal"),
                ValidationError::filter_missing_field("in"),
                ValidationError::FilterInEmpty,
                ValidationError::filter_missing_field("lt"),
                ValidationError::filter_missing_field("lte"),
                ValidationError::filter_missing_field("gt"),
                ValidationError::filter_missing_field("gte"),
                ValidationError::filter_missing_field("range"),
                ValidationError::filter_field_not_found("lt", "not_in_schema", source_kind.clone()),
                ValidationError::filter_value_type(
                    "equal",
                    "text_field",
                    DataType::Text,
                    source_kind.clone(),
                ),
                ValidationError::filter_value_type(
                    "lt",
                    "bool_field",
                    DataType::Boolean,
                    source_kind.clone(),
                ),
                ValidationError::filter_value_type(
                    "lte",
                    "number_field",
                    DataType::Number,
                    source_kind.clone(),
                ),
                ValidationError::filter_value_type(
                    "gte",
                    "number_field",
                    DataType::Number,
                    source_kind.clone(),
                ),
                ValidationError::filter_value_type(
                    "gt",
                    "timestamp_field",
                    DataType::Timestamp,
                    source_kind.clone(),
                ),
                ValidationError::filter_field_invalid_type(
                    "startswith",
                    "number_field",
                    vec![DataType::Text],
                    DataType::Number,
                ),
                ValidationError::filter_field_invalid_type(
                    "contains",
                    "bool_field",
                    vec![DataType::Text],
                    DataType::Boolean,
                ),
                ValidationError::filter_invalid_timestamp(
                    "gte",
                    "timestamp_field",
                    "invalid_timestamp",
                    chrono::DateTime::parse_from_rfc3339("invalid_timestamp").unwrap_err(),
                    source_kind.clone(),
                ),
                ValidationError::column_not_found("not_in_drilldown_or_metrics"),
                ValidationError::duplicate_ordered_column("valid_for_duplicate_column"),
                ValidationError::sort_not_found("not_in_schema"),
                ValidationError::duplicate_sort("valid_for_duplicate_sort"),
                ValidationError::ZeroLimit,
            ],
        ),
    ];

    for (query, schema, errs) in cases {
        let validation_errs =
            validate_extend(query, &schema).expect_err("invalid query passed validation");

        // using just `assert` doesn't say much about the not contained
        // error

        for err in errs.iter() {
            if !validation_errs.contains(&err) {
                panic!(
                    "validation error not found:\n{:#?}\nin\n{:#?}",
                    err, validation_errs
                );
            }
        }

        let errs_len = errs.len();
        let validation_errs_len = validation_errs.len();

        if errs_len > validation_errs_len {
            panic!(
                "expected more errors than validation returned; extra:\n{:#?}",
                errors_diff(&errs, &validation_errs)
            );
        } else if validation_errs_len > errs_len {
            panic!(
                "validation returned more errors than expected; extra:\n{:#?}",
                errors_diff(&validation_errs, &errs)
            )
        }

        if errs.len() != validation_errs.len() {}

        assert_eq!(errs.len(), validation_errs.len());
    }
}

/// Returns a list of validation errors that are part of errs_1, but not errs_2.
fn errors_diff(errs_1: &[ValidationError], errs_2: &[ValidationError]) -> Vec<ValidationError> {
    errs_1
        .iter()
        .filter(|e| !errs_2.contains(e))
        .cloned()
        .collect()
}

#[test]
fn test_valid_query() {
    let cases = vec![
        // minimal nested query
        (
            Query {
                source: Some(Box::new(Query::with_metric_ops(
                    vec![MetricOp::row_count()],
                ))),
                metrics: vec![Metric {
                    name: None,
                    op: MetricOp::row_count(),
                    filters: vec![],
                }],
                drilldown: vec![],
                filters: vec![],
                columns: vec![],
                sort: vec![],
                limit: None,
                totals: false,
            },
            schema_1(),
        ),
        // the opposite of the invalid query with all errors
        (
            Query {
                metrics: vec![
                    Metric {
                        name: Some("valid_sum_type".to_string()),
                        op: MetricOp::Sum {
                            fields: vec!["number_field".to_string(), "number_field_2".to_string()],
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("valid_avg_type".to_string()),
                        op: MetricOp::Avg {
                            field: "number_field".to_string(),
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("valid_quantile_number_type".to_string()),
                        op: MetricOp::Quantile {
                            field: "number_field".to_string(),
                            fraction: 0.0,
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("valid_quantile_timestamp_type".to_string()),
                        op: MetricOp::Quantile {
                            field: "timestamp_field".to_string(),
                            fraction: 1.0,
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("with_valid_filters".to_string()),
                        op: MetricOp::row_count(),
                        filters: vec![
                            Filter {
                                field: Some("text_field".to_string()),
                                kind: FilterKind::Equal("text_value".into()),
                                negate: false,
                            },
                            Filter {
                                field: Some("number_field".to_string()),
                                kind: FilterKind::Lt(3.into()),
                                negate: true,
                            },
                        ],
                    },
                ],
                drilldown: vec![Drilldown {
                    name: Some("test_drilldown".to_string()),
                    field: "number_field_2".to_string(),
                }],
                filters: vec![
                    Filter {
                        field: None,
                        kind: FilterKind::And(vec![
                            Filter {
                                field: Some("number_field".to_string()),
                                kind: FilterKind::Equal(2.into()),
                                negate: false,
                            },
                            Filter {
                                field: Some("text_field".to_string()),
                                kind: FilterKind::Equal("value".into()),
                                negate: true,
                            },
                        ]),
                        negate: true,
                    },
                    Filter {
                        field: None,
                        kind: FilterKind::Or(vec![
                            Filter {
                                field: Some("bool_field".to_string()),
                                kind: FilterKind::Equal(true.into()),
                                negate: false,
                            },
                            Filter {
                                field: Some("timestamp_field".to_string()),
                                kind: FilterKind::Lt("2021-12-02T00:00:00.000Z".into()),
                                negate: true,
                            },
                            Filter {
                                field: Some("number_field".to_string()),
                                kind: FilterKind::Gte(30.into()),
                                negate: false,
                            },
                        ]),
                        negate: false,
                    },
                    Filter {
                        field: Some("text_field".to_string()),
                        kind: FilterKind::Equal(FilterValue::Null),
                        negate: false,
                    },
                    Filter {
                        field: Some("bool_field".to_string()),
                        kind: FilterKind::Equal(FilterValue::Null),
                        negate: false,
                    },
                    Filter {
                        field: Some("number_field".to_string()),
                        kind: FilterKind::Equal(FilterValue::Null),
                        negate: false,
                    },
                    Filter {
                        field: Some("timestamp_field".to_string()),
                        kind: FilterKind::Equal(FilterValue::Null),
                        negate: false,
                    },
                    Filter {
                        field: Some("text_field".to_string()),
                        kind: FilterKind::Gte("value".into()),
                        negate: false,
                    },
                    Filter {
                        field: Some("bool_field".to_string()),
                        kind: FilterKind::Lte(true.into()),
                        negate: false,
                    },
                    Filter {
                        field: Some("number_field".to_string()),
                        kind: FilterKind::Equal(1.into()),
                        negate: false,
                    },
                    Filter {
                        field: Some("number_field".to_string()),
                        kind: FilterKind::Lt("23412.324".into()),
                        negate: true,
                    },
                    Filter {
                        field: Some("timestamp_field".to_string()),
                        kind: FilterKind::Gte("2020-02-20T20:20:20.202Z".into()),
                        negate: false,
                    },
                ],
                columns: vec![
                    "valid_avg_type".to_string(),
                    "test_drilldown".to_string(),
                    "valid_quantile_number_type".to_string(),
                ],
                sort: vec![
                    Sort {
                        field: "test_drilldown".to_string(),
                        direction: Direction::Desc,
                        nulls: Nulls::First,
                    },
                    Sort {
                        field: "valid_sum_type".to_string(),
                        direction: Direction::Asc,
                        nulls: Nulls::Last,
                    },
                ],
                limit: Some(10),
                source: None,
                totals: true,
            },
            Schema::with_fields(&[
                ("text_field", DataType::Text),
                ("bool_field", DataType::Boolean),
                ("number_field", DataType::Number),
                ("number_field_2", DataType::Number),
                ("timestamp_field", DataType::Timestamp),
            ]),
        ),
        // nested query
        (
            Query {
                source: Some(Box::new(Query {
                    source: Some(Box::new(Query {
                        source: None,
                        metrics: vec![
                            Metric {
                                name: Some("number_sum".to_string()),
                                op: MetricOp::Sum {
                                    fields: vec![
                                        "number_field".to_string(),
                                        "number_field_2".to_string(),
                                    ],
                                },
                                filters: vec![],
                            },
                            Metric {
                                name: Some("timestamp_quantile".to_string()),
                                op: MetricOp::Quantile {
                                    field: "timestamp_field".to_string(),
                                    fraction: 0.6,
                                },
                                filters: vec![],
                            },
                        ],
                        drilldown: vec![
                            Drilldown {
                                name: Some("bool_drilldown".to_string()),
                                field: "bool_field".to_string(),
                            },
                            Drilldown {
                                name: Some("text_drilldown".to_string()),
                                field: "text_field".to_string(),
                            },
                            Drilldown {
                                name: Some("text_2_drilldown".to_string()),
                                field: "text_field_2".to_string(),
                            },
                        ],
                        filters: vec![],
                        columns: vec![],
                        sort: vec![],
                        limit: None,
                        totals: false,
                    })),
                    metrics: vec![
                        Metric {
                            name: Some("number_sum_avg".to_string()),
                            op: MetricOp::Avg {
                                field: "number_sum".to_string(),
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("number_sum_quantile".to_string()),
                            op: MetricOp::Quantile {
                                field: "number_sum".to_string(),
                                fraction: 0.3,
                            },
                            filters: vec![],
                        },
                        Metric {
                            name: Some("text_2_count_distinct".to_string()),
                            op: MetricOp::distinct_count(vec!["text_2_drilldown".to_string()]),
                            filters: vec![],
                        },
                    ],
                    drilldown: vec![
                        Drilldown {
                            name: Some("bool_drilldown".to_string()),
                            field: "bool_drilldown".to_string(),
                        },
                        Drilldown {
                            name: Some("text_drilldown".to_string()),
                            field: "text_drilldown".to_string(),
                        },
                    ],
                    filters: vec![],
                    columns: vec![],
                    sort: vec![],
                    limit: None,
                    totals: false,
                })),
                metrics: vec![
                    Metric {
                        name: Some("avg_quantile_sum".to_string()),
                        op: MetricOp::Sum {
                            fields: vec![
                                "number_sum_avg".to_string(),
                                "number_sum_quantile".to_string(),
                            ],
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: Some("text_2_count_avg".to_string()),
                        op: MetricOp::Avg {
                            field: "text_2_count_distinct".to_string(),
                        },
                        filters: vec![],
                    },
                ],
                drilldown: vec![Drilldown {
                    name: Some("bool_drilldown".to_string()),
                    field: "bool_drilldown".to_string(),
                }],
                filters: vec![],
                columns: vec![],
                sort: vec![],
                limit: Some(10),
                totals: false,
            },
            Schema::with_fields(&[
                ("number_field", DataType::Number),
                ("number_field_2", DataType::Number),
                ("bool_field", DataType::Boolean),
                ("text_field", DataType::Text),
                ("text_field_2", DataType::Text),
                ("timestamp_field", DataType::Timestamp),
            ]),
        ),
    ];

    for (query, schema) in cases.into_iter() {
        validate_extend(query, &schema).unwrap();
    }
}
