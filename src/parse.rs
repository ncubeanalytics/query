//! Parse a JSON query into structs.

use serde::Deserialize;
use serde_json::Value;

// define:
// sort
// metric
// filter (including combinators)
// drilldown

#[derive(Deserialize)]
pub struct Query {
    pub metrics: Vec<Metric>,
    pub drilldown: Vec<Drilldown>,
    pub filters: Vec<Filter>,
    pub source: Option<Box<Query>>,
    pub sort: Vec<Sort>,
    pub columns: Vec<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct Metric {
    pub name: Option<String>,
    #[serde(flatten)]
    pub op: MetricOp,
    #[serde(default)]
    pub filters: Vec<Filter>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case", tag = "op")]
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
    Percentile {
        field: String,
        fractions: Vec<f32>,
    },
    First {
        field: String,
        sort: Vec<Sort>,
    },
    Last {
        field: String,
        sort: Vec<Sort>,
    },
    Nth {
        field: String,
        sort: Vec<Sort>,
        position: u32,
    },
    ArrayAgg {
        field: String,
        sort: Vec<Sort>,
    },
    StringAgg {
        field: String,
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

#[derive(Debug, Deserialize)]
pub struct Drilldown {
    pub name: Option<String>,
    pub field: String,
}

#[cfg(test)]
mod test {
    use super::*;

    use serde_json::json;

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

    // TODO:
    #[test]
    fn test_parse_metric() {}

    #[test]
    fn test_parse_query() {}
}
