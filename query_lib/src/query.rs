//! Parse a JSON query into structs.

use std::fmt;

use serde::{Deserialize, Serialize, Serializer};

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(PartialEq))]
#[serde(deny_unknown_fields)]
pub struct Query {
    #[serde(default)]
    pub metrics: Vec<Metric>,
    #[serde(default, rename = "fields")]
    pub drilldown: Vec<Drilldown>,
    #[serde(default)]
    pub filters: Vec<Filter>,
    #[serde(default)]
    pub source: Option<Box<Query>>,
    #[serde(default)]
    pub sort: Vec<Sort>,
    #[serde(default, rename = "field_order")]
    pub columns: Vec<String>,
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(default)]
    pub totals: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Metric {
    pub name: Option<String>,
    #[serde(flatten)]
    pub op: MetricOp,
    #[serde(default)]
    pub filters: Vec<Filter>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", tag = "op")]
#[cfg_attr(test, derive(PartialEq))]
pub enum MetricOp {
    Sum {
        fields: Vec<String>,
    },
    Avg {
        field: String,
    },
    Max {
        field: String,
    },
    Min {
        field: String,
    },
    Count {
        #[serde(default)]
        approximate: bool, // could consider making this true as default, or as a config option
        #[serde(default)]
        distinct_on: Vec<String>,
    },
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

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Sort {
    pub field: String,
    #[serde(default)]
    pub direction: Direction,
    #[serde(default)]
    pub nulls: Nulls,
}

#[derive(Debug, Deserialize, Serialize)]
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

#[derive(Debug, Deserialize, Serialize)]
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

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Filter {
    pub field: Option<String>,
    #[serde(flatten)]
    pub kind: FilterKind,
    #[serde(default)]
    pub negate: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(PartialEq))]
pub enum FilterKind {
    And(Vec<Filter>),
    Or(Vec<Filter>),
    Equal(FilterValue),
    In(Vec<FilterValue>),
    Lt(FilterValue),
    Lte(FilterValue),
    Gt(FilterValue),
    Gte(FilterValue),
    Range([FilterValue; 2]),
    StartsWith(String),
    Contains(String),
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

impl Serialize for FilterValue {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            FilterValue::Null => serializer.serialize_none(),
            FilterValue::Text(text) => serializer.serialize_str(text),
            FilterValue::Number(number) => serializer.serialize_f64(*number),
            FilterValue::Boolean(boolean) => serializer.serialize_bool(*boolean),
        }
    }
}

impl fmt::Display for FilterValue {
    /// Display the filter value as a string.
    /// Booleans: "true"/"false";
    /// Text: "the text";
    /// Numbers: "-123.321"
    /// Null: "NULL"
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        use FilterValue::*;

        match self {
            Boolean(boolean) => write!(f, "{}", boolean),
            Text(text) => write!(f, "{}", text),
            Number(number) => write!(f, "{}", number),
            Null => write!(f, "NULL"),
        }
    }
}

impl From<i64> for FilterValue {
    fn from(number: i64) -> FilterValue {
        FilterValue::Number(number as f64)
    }
}

impl From<f64> for FilterValue {
    fn from(number: f64) -> FilterValue {
        FilterValue::Number(number)
    }
}

impl From<&str> for FilterValue {
    fn from(text: &str) -> FilterValue {
        FilterValue::Text(text.to_string())
    }
}

impl From<bool> for FilterValue {
    fn from(boolean: bool) -> FilterValue {
        FilterValue::Boolean(boolean)
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(untagged)]
enum QueryRequestField {
    String(String),
    Object { field: String, name: Option<String> },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(from = "QueryRequestField")]
#[cfg_attr(test, derive(PartialEq))]
pub struct Drilldown {
    pub field: String,
    pub name: Option<String>,
}

impl From<QueryRequestField> for Drilldown {
    fn from(f: QueryRequestField) -> Self {
        match f {
            QueryRequestField::String(s) => Self {
                name: None,
                field: s,
            },
            QueryRequestField::Object { field, name } => Self { field, name },
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;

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
                FilterKind::Equal(20.into()),
                true,
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "in": [1,2,3]
                }
                "#,
                FilterKind::In(vec![1.into(), 2.into(), 3.into()]),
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
                FilterKind::Lt(100.into()),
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
                FilterKind::Lte(312.into()),
                true,
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "gt": 201
                }
                "#,
                FilterKind::Gt(201.into()),
                false,
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "gte": 333
                }
                "#,
                FilterKind::Gte(333.into()),
                false,
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "range": [1,5]
                }
                "#,
                FilterKind::Range([1.into(), 5.into()]),
                false,
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "startswith": "a"
                }
                "#,
                FilterKind::StartsWith("a".to_owned()),
                false,
            ),
            (
                r#"
                {
                    "field": "field_name",
                    "contains": "b"
                }
                "#,
                FilterKind::Contains("b".to_owned()),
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
                            kind: FilterKind::Gt(1000.into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("lte_field".to_string()),
                            kind: FilterKind::Lte(2000.into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("range_field".to_string()),
                            kind: FilterKind::Range([200.into(), 800.into()]),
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
                            kind: FilterKind::Lte(1000.into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("field_name".to_string()),
                            kind: FilterKind::Gt(2000.into()),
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
                                    kind: FilterKind::Equal("value".into()),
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
                                            kind: FilterKind::Equal(FilterValue::Null),
                                            negate: true,
                                        },
                                        Filter {
                                            field: Some("nested_and_2".to_string()),
                                            kind: FilterKind::Equal(FilterValue::Null),
                                            negate: false,
                                        },
                                    ]),
                                    negate: false,
                                },
                                Filter {
                                    field: Some("or_nest".to_string()),
                                    kind: FilterKind::Equal(false.into()),
                                    negate: false,
                                },
                            ]),
                            negate: true,
                        },
                        Filter {
                            field: Some("field_test".to_string()),
                            kind: FilterKind::Lt(20.3.into()),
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
                    "op": "count",
                    "distinct_on": ["field_1", "field_2"]
                }
                "#,
                Metric {
                    name: None,
                    op: MetricOp::distinct_count(vec![
                        "field_1".to_string(),
                        "field_2".to_string(),
                    ]),
                    filters: vec![],
                },
            ),
            (
                r#"
                {
                    "op": "count"
                }
                "#,
                Metric {
                    name: None,
                    op: MetricOp::row_count(),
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
                            kind: FilterKind::Lte(20.into()),
                            negate: false,
                        },
                        Filter {
                            field: Some("name_of_another_field".to_string()),
                            kind: FilterKind::In(vec![1.into(), 2.into(), 3.into()]),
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
                        "op": "count",
                        "distinct_on": ["field_3"]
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
                "fields": [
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
                "field_order": ["field_5", "custom_sum_name", "count_distinct_field_3"],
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
                        op: MetricOp::distinct_count(vec!["field_3".to_string()]),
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
                        kind: FilterKind::Gte("2018-01-26T18:30:09Z".into()),
                        negate: false,
                    },
                    Filter {
                        field: Some("field_6".to_string()),
                        kind: FilterKind::Lt("2022-01-26T18:30:09Z".into()),
                        negate: false,
                    },
                    Filter {
                        field: Some("field_7".to_string()),
                        kind: FilterKind::Equal(100.into()),
                        negate: true,
                    },
                    Filter {
                        field: None,
                        kind: FilterKind::Or(vec![
                            Filter {
                                field: Some("field_x".to_string()),
                                kind: FilterKind::Equal(20.into()),
                                negate: false,
                            },
                            Filter {
                                field: Some("field_x".to_string()),
                                kind: FilterKind::Equal(30.into()),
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

    #[test]
    fn test_filter_value_ser_deser() {
        let cases = [
            FilterValue::Null,
            FilterValue::Text("".to_string()),
            FilterValue::Text("test".to_string()),
            FilterValue::Text("-1512312.123".to_string()),
            FilterValue::Number(0.0),
            FilterValue::Number(1.0),
            FilterValue::Number(-1.0),
            FilterValue::Number(f64::MAX),
            FilterValue::Number(f64::MIN),
            FilterValue::Boolean(false),
            FilterValue::Boolean(true),
        ];

        for value in &cases {
            let serialized = serde_json::to_vec(value).unwrap();
            let deserialized: FilterValue = serde_json::from_slice(&serialized).unwrap();

            assert_eq!(&deserialized, value);
        }
    }
}
