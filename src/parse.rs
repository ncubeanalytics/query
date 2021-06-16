//! Parse a JSON query into structs.

use std::fmt;

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub metrics: Vec<Metric>,
    #[serde(default)]
    pub drilldown: Vec<Drilldown>,
    #[serde(default)]
    pub filters: Vec<Filter>,
    #[serde(default)]
    pub source: Option<Box<Query>>,
    #[serde(default)]
    pub sort: Vec<Sort>,
    #[serde(default)]
    pub columns: Vec<String>,
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(default)]
    pub totals: bool,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Metric {
    pub name: Option<String>,
    #[serde(flatten)]
    pub op: MetricOp,
    #[serde(default)]
    pub filters: Vec<Filter>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case", tag = "op")]
#[cfg_attr(test, derive(PartialEq))]
pub enum MetricOp {
    Sum {
        fields: Vec<String>,
    },
    Avg {
        field: String,
    },
    CountDistinct {
        fields: Vec<String>,
    },
    RowCount,
    Quantile {
        field: String,
        fraction: f32,
    },
    First {
        field: String,
        #[serde(default)]
        sort: Vec<Sort>,
    },
    Last {
        field: String,
        #[serde(default)]
        sort: Vec<Sort>,
    },
    Nth {
        field: String,
        #[serde(default)]
        sort: Vec<Sort>,
        position: u32,
    },
    ArrayAgg {
        field: String,
        #[serde(default)]
        sort: Vec<Sort>,
    },
    StringAgg {
        field: String,
        #[serde(default)]
        sort: Vec<Sort>,
    },
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Sort {
    pub field: String,
    #[serde(default)]
    pub direction: Direction,
    #[serde(default)]
    pub nulls: Nulls,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(PartialEq))]
pub enum Direction {
    Asc,
    Desc,
}

impl Default for Direction {
    fn default() -> Direction {
        Direction::Asc
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(PartialEq))]
pub enum Nulls {
    First,
    Last,
}

impl Default for Nulls {
    fn default() -> Nulls {
        Nulls::Last
    }
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Filter {
    pub field: Option<String>,
    #[serde(flatten)]
    pub kind: FilterKind,
    #[serde(default)]
    pub negate: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(PartialEq))]
pub enum FilterKind {
    And(Vec<Filter>),
    Or(Vec<Filter>),
    Equal(Value),
    In(Vec<Value>),
    Lt(Value),
    Lte(Value),
    Gt(Value),
    Gte(Value),
    Range([Value; 2]),
}

#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub enum FilterValue {
    Null,
    Text(String),
    Number(f64),
    Boolean(bool),
}

impl<'de> Deserialize<'de> for FilterValue {
    fn deserialize<D>(deserializer: D) -> Result<FilterValue, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use serde::de::Visitor;

        struct FilterValueVisitor;

        impl<'de> Visitor<'de> for FilterValueVisitor {
            type Value = FilterValue;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                write!(f, "a valid JSON string, number or boolean value")
            }

            #[inline]
            fn visit_str<E>(self, value: &str) -> Result<FilterValue, E> {
                Ok(FilterValue::Text(value.to_string()))
            }

            #[inline]
            fn visit_i64<E>(self, value: i64) -> Result<FilterValue, E>
            where
                E: serde::de::Error,
            {
                self.visit_f64(value as f64)
            }

            #[inline]
            fn visit_u64<E>(self, value: u64) -> Result<FilterValue, E>
            where
                E: serde::de::Error,
            {
                self.visit_f64(value as f64)
            }

            #[inline]
            fn visit_f64<E>(self, value: f64) -> Result<FilterValue, E> {
                Ok(FilterValue::Number(value))
            }

            #[inline]
            fn visit_bool<E>(self, value: bool) -> Result<FilterValue, E> {
                Ok(FilterValue::Boolean(value))
            }

            #[inline]
            fn visit_none<E>(self) -> Result<FilterValue, E> {
                Ok(FilterValue::Null)
            }

            #[inline]
            fn visit_some<D>(self, deserializer: D) -> Result<FilterValue, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                Deserialize::deserialize(deserializer)
            }

            #[inline]
            fn visit_unit<E>(self) -> Result<FilterValue, E> {
                Ok(FilterValue::Null)
            }
        }

        deserializer.deserialize_any(FilterValueVisitor)
    }
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Drilldown {
    pub name: Option<String>,
    pub field: String,
}

#[cfg(test)]
mod test {
    use super::*;

    use serde_json::json;

    #[test]
    fn test_parse_filter_value() {
        let cases = [
            ("null", FilterValue::Null),
            ("1", FilterValue::Number(1.0)),
            ("1.2", FilterValue::Number(1.2)),
            ("-1", FilterValue::Number(-1.0)),
            ("true", FilterValue::Boolean(true)),
            ("false", FilterValue::Boolean(false)),
            (r#""text""#, FilterValue::Text("text".to_string())),
        ];

        for (raw, value) in &cases {
            let parsed: FilterValue = serde_json::from_str(raw).unwrap();

            assert_eq!(&parsed, value);
        }
    }

    #[test]
    fn test_parse_filter() {
        let cases = [
            (
                r#"
                {
                    "field": "field_name",
                    "equal": 20,
                    "negate": true
                }
                "#,
                FilterKind::Equal(json!(20)),
                true,
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "in": [1,2,3]
                }
                "#,
                FilterKind::In(vec![json!(1), json!(2), json!(3)]),
                false,
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "lt": 100,
                    "negate": false
                }
                "#,
                FilterKind::Lt(json!(100)),
                false,
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "lte": 312,
                    "negate": true
                }
                "#,
                FilterKind::Lte(json!(312)),
                true,
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "gt": 201
                }
                "#,
                FilterKind::Gt(json!(201)),
                false,
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "gte": 333
                }
                "#,
                FilterKind::Gte(json!(333)),
                false,
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "range": [1,5]
                }
                "#,
                FilterKind::Range([json!(1), json!(5)]),
                false,
            ),
        ];

        for (raw, kind, negated) in &cases {
            let filter: Filter = serde_json::from_str(raw).unwrap();

            assert_eq!(filter.field, Some("field_name".to_string()));
            assert_eq!(&filter.kind, kind);
            assert_eq!(&filter.negate, negated);
        }
    }

    #[test]
    fn test_parse_filter_combinators() {
        let cases = [
            (
                r#"
                {
                    "or": []
                }
                "#,
                Filter {
                    field: None,
                    kind: FilterKind::Or(vec![]),
                    negate: false,
                },
            ),
            (
                r#"
                {
                    "and": []
                }
                "#,
                Filter {
                    field: None,
                    kind: FilterKind::And(vec![]),
                    negate: false,
                },
            ),
            (
                r#"
                {
                    "or": [],
                    "negate": true
                }
                "#,
                Filter {
                    field: None,
                    kind: FilterKind::Or(vec![]),
                    negate: true,
                },
            ),
            (
                r#"
                {
                    "and": [],
                    "negate": true
                }
                "#,
                Filter {
                    field: None,
                    kind: FilterKind::And(vec![]),
                    negate: true,
                },
            ),
            (
                r#"
                {
                    "and": [
                        {
                            "field": "gt_field",
                            "gt": 1000
                        },
                        {
                            "field": "lte_field",
                            "lte": 2000
                        },
                        {
                            "field": "range_field",
                            "range": [200, 800]
                        }
                    ]
                }
                "#,
                Filter {
                    field: None,
                    kind: FilterKind::And(vec![
                        Filter {
                            field: Some("gt_field".to_string()),
                            kind: FilterKind::Gt(json!(1000)),
                            negate: false,
                        },
                        Filter {
                            field: Some("lte_field".to_string()),
                            kind: FilterKind::Lte(json!(2000)),
                            negate: false,
                        },
                        Filter {
                            field: Some("range_field".to_string()),
                            kind: FilterKind::Range([json!(200), json!(800)]),
                            negate: false,
                        },
                    ]),
                    negate: false,
                },
            ),
            (
                r#"
                {
                    "or": [
                        {
                            "field": "field_name",
                            "lte": 1000
                        },
                        {
                            "field": "field_name",
                            "gt": 2000
                        }
                    ]
                }
                "#,
                Filter {
                    field: None,
                    kind: FilterKind::Or(vec![
                        Filter {
                            field: Some("field_name".to_string()),
                            kind: FilterKind::Lte(json!(1000)),
                            negate: false,
                        },
                        Filter {
                            field: Some("field_name".to_string()),
                            kind: FilterKind::Gt(json!(2000)),
                            negate: false,
                        },
                    ]),
                    negate: false,
                },
            ),
            (
                r#"
                {
                    "or": [
                        {
                            "and": [
                                {
                                    "or": [
                                        {
                                            "and": [],
                                            "negate": true
                                        },
                                        {
                                            "or": []
                                        }
                                    ]
                                },
                                {
                                    "field": "test_field",
                                    "equal": "value"
                                }
                            ]
                        },
                        {
                            "or": [
                                {
                                    "and":  [
                                        {
                                            "field": "nested_and",
                                            "equal": null,
                                            "negate": true
                                        },
                                        {
                                            "field": "nested_and_2",
                                            "equal": null
                                        }
                                    ]
                                },
                                {
                                    "field": "or_nest",
                                    "equal": false
                                }
                            ],
                            "negate": true
                        },
                        {
                            "field": "field_test",
                            "lt": 20.3,
                            "negate": false
                        }
                    ]
                }
                "#,
                Filter {
                    field: None,
                    kind: FilterKind::Or(vec![
                        Filter {
                            field: None,
                            kind: FilterKind::And(vec![
                                Filter {
                                    field: None,
                                    kind: FilterKind::Or(vec![
                                        Filter {
                                            field: None,
                                            kind: FilterKind::And(vec![]),
                                            negate: true,
                                        },
                                        Filter {
                                            field: None,
                                            kind: FilterKind::Or(vec![]),
                                            negate: false,
                                        },
                                    ]),
                                    negate: false,
                                },
                                Filter {
                                    field: Some("test_field".to_string()),
                                    kind: FilterKind::Equal(json!("value")),
                                    negate: false,
                                },
                            ]),
                            negate: false,
                        },
                        Filter {
                            field: None,
                            kind: FilterKind::Or(vec![
                                Filter {
                                    field: None,
                                    kind: FilterKind::And(vec![
                                        Filter {
                                            field: Some("nested_and".to_string()),
                                            kind: FilterKind::Equal(json!(null)),
                                            negate: true,
                                        },
                                        Filter {
                                            field: Some("nested_and_2".to_string()),
                                            kind: FilterKind::Equal(json!(null)),
                                            negate: false,
                                        },
                                    ]),
                                    negate: false,
                                },
                                Filter {
                                    field: Some("or_nest".to_string()),
                                    kind: FilterKind::Equal(json!(false)),
                                    negate: false,
                                },
                            ]),
                            negate: true,
                        },
                        Filter {
                            field: Some("field_test".to_string()),
                            kind: FilterKind::Lt(json!(20.3)),
                            negate: false,
                        },
                    ]),
                    negate: false,
                },
            ),
        ];

        for (raw, filter) in &cases {
            let parsed: Filter = serde_json::from_str(raw).unwrap();

            assert_eq!(&parsed, filter);
        }
    }

    #[test]
    fn test_parse_sort() {
        let cases = [
            (
                r#"
                {
                    "field": "field_name"
                }
                "#,
                Sort {
                    field: "field_name".to_string(),
                    direction: Direction::Asc,
                    nulls: Nulls::Last,
                },
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "direction": "asc"
                }
                "#,
                Sort {
                    field: "field_name".to_string(),
                    direction: Direction::Asc,
                    nulls: Nulls::Last,
                },
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "direction": "desc"
                }
                "#,
                Sort {
                    field: "field_name".to_string(),
                    direction: Direction::Desc,
                    nulls: Nulls::Last,
                },
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "nulls": "last"
                }
                "#,
                Sort {
                    field: "field_name".to_string(),
                    direction: Direction::Asc,
                    nulls: Nulls::Last,
                },
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "nulls": "first"
                }
                "#,
                Sort {
                    field: "field_name".to_string(),
                    direction: Direction::Asc,
                    nulls: Nulls::First,
                },
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "direction": "desc",
                    "nulls": "first"
                }
                "#,
                Sort {
                    field: "field_name".to_string(),
                    direction: Direction::Desc,
                    nulls: Nulls::First,
                },
            ),
        ];

        for (raw, sort) in &cases {
            let parsed: Sort = serde_json::from_str(raw).unwrap();

            assert_eq!(&parsed, sort);
        }
    }

    #[test]
    fn test_parse_metric() {
        let cases = [
            (
                r#"
                {
                    "name": "test",
                    "op": "sum",
                    "fields": ["field_1", "field_2", "field_3"]
                }
                "#,
                Metric {
                    name: Some("test".to_string()),
                    op: MetricOp::Sum {
                        fields: vec![
                            "field_1".to_string(),
                            "field_2".to_string(),
                            "field_3".to_string(),
                        ],
                    },
                    filters: vec![],
                },
            ),
            (
                r#"
                {
                    "op": "avg",
                    "field": "field_name"
                }
                "#,
                Metric {
                    name: None,
                    op: MetricOp::Avg {
                        field: "field_name".to_string(),
                    },
                    filters: vec![],
                },
            ),
            (
                r#"
                {
                    "op": "count_distinct",
                    "fields": ["field_1", "field_2"]
                }
                "#,
                Metric {
                    name: None,
                    op: MetricOp::CountDistinct {
                        fields: vec!["field_1".to_string(), "field_2".to_string()],
                    },
                    filters: vec![],
                },
            ),
            (
                r#"
                {
                    "op": "row_count"
                }
                "#,
                Metric {
                    name: None,
                    op: MetricOp::RowCount,
                    filters: vec![],
                },
            ),
            (
                r#"
                {
                    "op": "quantile",
                    "field": "test_field",
                    "fraction": 0.1
                }
                "#,
                Metric {
                    name: None,
                    op: MetricOp::Quantile {
                        field: "test_field".to_string(),
                        fraction: 0.1,
                    },
                    filters: vec![],
                },
            ),
            (
                r#"
                {
                    "op": "first",
                    "field": "field_name",
                    "sort": [
                        {
                            "field": "another_field_name",
                            "direction": "desc",
                            "nulls": "first"
                        },
                        {
                            "field": "yet_another_field_name"
                        }
                    ]
                }
                "#,
                Metric {
                    name: None,
                    op: MetricOp::First {
                        field: "field_name".to_string(),
                        sort: vec![
                            Sort {
                                field: "another_field_name".to_string(),
                                direction: Direction::Desc,
                                nulls: Nulls::First,
                            },
                            Sort {
                                field: "yet_another_field_name".to_string(),
                                direction: Direction::Asc,
                                nulls: Nulls::Last,
                            },
                        ],
                    },
                    filters: vec![],
                },
            ),
            (
                r#"
                {
                    "op": "last",
                    "field": "field_name"
                }
                "#,
                Metric {
                    name: None,
                    op: MetricOp::Last {
                        field: "field_name".to_string(),
                        sort: vec![],
                    },
                    filters: vec![],
                },
            ),
            (
                r#"
                {
                    "op": "nth",
                    "field": "field_name",
                    "position": 12
                }
                "#,
                Metric {
                    name: None,
                    op: MetricOp::Nth {
                        field: "field_name".to_string(),
                        position: 12,
                        sort: vec![],
                    },
                    filters: vec![],
                },
            ),
            (
                r#"
                {
                    "op": "array_agg",
                    "field": "test"
                }
                "#,
                Metric {
                    name: None,
                    op: MetricOp::ArrayAgg {
                        field: "test".to_string(),
                        sort: vec![],
                    },
                    filters: vec![],
                },
            ),
            (
                r#"
                {
                    "op": "string_agg",
                    "field": "test_field"
                }
                "#,
                Metric {
                    name: None,
                    op: MetricOp::StringAgg {
                        field: "test_field".to_string(),
                        sort: vec![],
                    },
                    filters: vec![],
                },
            ),
            (
                r#"
                {
                    "op": "sum",
                    "fields": ["field"],
                    "filters": [
                        {
                            "field": "name_of_field",
                            "lte": 20
                        },
                        {
                            "field": "name_of_another_field",
                            "in": [1,2,3],
                            "negate": true
                        }
                    ]
                }
                "#,
                Metric {
                    name: None,
                    op: MetricOp::Sum {
                        fields: vec!["field".to_string()],
                    },
                    filters: vec![
                        Filter {
                            field: Some("name_of_field".to_string()),
                            kind: FilterKind::Lte(json!(20)),
                            negate: false,
                        },
                        Filter {
                            field: Some("name_of_another_field".to_string()),
                            kind: FilterKind::In(vec![json!(1), json!(2), json!(3)]),
                            negate: true,
                        },
                    ],
                },
            ),
        ];

        for (raw, metric) in &cases {
            let parsed: Metric = serde_json::from_str(raw).unwrap();

            assert_eq!(&parsed, metric);
        }
    }

    #[test]
    fn test_parse_query() {
        let cases = [(
            r#"
            {
                "metrics": [
                    {
                        "name": "custom_sum_name",
                        "op": "sum",
                        "fields": ["field_1", "field_2"]
                    },
                    {
                        "op": "count_distinct",
                        "fields": ["field_3"]
                    },
                    {
                        "op": "last",
                        "field": "field_name",
                        "sort": [
                            {
                                "field": "another_field_name",
                                "direction": "desc",
                                "nulls": "first"
                            }
                        ]
                    }
                ],
                "drilldown": [
                    {
                        "name": "custom_drilldown_name",
                        "field": "field_4"
                    },
                    {
                        "field": "field_5"
                    }
                ],
                "filters": [
                    {
                        "field": "field_6",
                        "gte": "2018-01-26T18:30:09Z"
                    },
                    {
                        "field": "field_6",
                        "lt": "2022-01-26T18:30:09Z"
                    },
                    {
                        "field": "field_7",
                        "equal": 100,
                        "negate": true
                    },
                    {
                        "or": [
                            {
                                "field": "field_x",
                                "equal": 20
                            },
                            {
                                "field": "field_x",
                                "equal": 30
                            }
                        ]
                    }
                ],
                "source": {
                    "metrics": []
                },
                "sort": [
                    {
                        "field": "count_distinct_field_3",
                        "direction": "desc"
                    },
                    {
                        "field": "custom_sum_name",
                        "nulls": "first"
                    },
                    {
                        "field": "field_5"
                    }
                ],
                "columns": ["field_5", "custom_sum_name", "count_distinct_field_3"],
                "limit": 20,
                "totals": true
            }
            "#,
            Query {
                metrics: vec![
                    Metric {
                        name: Some("custom_sum_name".to_string()),
                        op: MetricOp::Sum {
                            fields: vec!["field_1".to_string(), "field_2".to_string()],
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: None,
                        op: MetricOp::CountDistinct {
                            fields: vec!["field_3".to_string()],
                        },
                        filters: vec![],
                    },
                    Metric {
                        name: None,
                        op: MetricOp::Last {
                            field: "field_name".to_string(),
                            sort: vec![Sort {
                                field: "another_field_name".to_string(),
                                direction: Direction::Desc,
                                nulls: Nulls::First,
                            }],
                        },
                        filters: vec![],
                    },
                ],
                drilldown: vec![
                    Drilldown {
                        name: Some("custom_drilldown_name".to_string()),
                        field: "field_4".to_string(),
                    },
                    Drilldown {
                        name: None,
                        field: "field_5".to_string(),
                    },
                ],
                filters: vec![
                    Filter {
                        field: Some("field_6".to_string()),
                        kind: FilterKind::Gte(json!("2018-01-26T18:30:09Z")),
                        negate: false,
                    },
                    Filter {
                        field: Some("field_6".to_string()),
                        kind: FilterKind::Lt(json!("2022-01-26T18:30:09Z")),
                        negate: false,
                    },
                    Filter {
                        field: Some("field_7".to_string()),
                        kind: FilterKind::Equal(json!(100)),
                        negate: true,
                    },
                    Filter {
                        field: None,
                        kind: FilterKind::Or(vec![
                            Filter {
                                field: Some("field_x".to_string()),
                                kind: FilterKind::Equal(json!(20)),
                                negate: false,
                            },
                            Filter {
                                field: Some("field_x".to_string()),
                                kind: FilterKind::Equal(json!(30)),
                                negate: false,
                            },
                        ]),
                        negate: false,
                    },
                ],
                source: Some(Box::new(Query {
                    metrics: vec![],
                    drilldown: vec![],
                    filters: vec![],
                    source: None,
                    sort: vec![],
                    columns: vec![],
                    limit: None,
                    totals: false,
                })),
                sort: vec![
                    Sort {
                        field: "count_distinct_field_3".to_string(),
                        direction: Direction::Desc,
                        nulls: Nulls::Last,
                    },
                    Sort {
                        field: "custom_sum_name".to_string(),
                        direction: Direction::Asc,
                        nulls: Nulls::First,
                    },
                    Sort {
                        field: "field_5".to_string(),
                        direction: Direction::Asc,
                        nulls: Nulls::Last,
                    },
                ],
                columns: vec![
                    "field_5".to_string(),
                    "custom_sum_name".to_string(),
                    "count_distinct_field_3".to_string(),
                ],
                limit: Some(20),
                totals: true,
            },
        )];

        for (raw, query) in &cases {
            let parsed: Query = serde_json::from_str(raw).unwrap();

            assert_eq!(&parsed, query);
        }
    }
}
