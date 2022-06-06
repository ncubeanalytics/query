use super::build_sql;
use lib::query::{Drilldown, Filter, FilterKind, Query};
use lib::schema::DataType;
use lib::validate::{ExtendedQueries, ExtendedQuery, Fields};

#[test]
fn string_like_startswith() {
    let q = ExtendedQueries {
        queries: vec![ExtendedQuery {
            query: Query {
                metrics: vec![],
                drilldown: vec![Drilldown::with_field("text_field")],
                filters: vec![Filter {
                    field: Some("text_field".to_string()),
                    kind: FilterKind::StartsWith("abc".to_owned()),
                    negate: false,
                }],
                source: None,
                sort: vec![],
                columns: vec![],
                limit: None,
                totals: false,
            },
            source_fields: Fields::from([("text_field".to_owned(), DataType::Text)]),
        }],
    };
    let query = build_sql(&q, "table", "is_totals");
    let expected = r#"SELECT text_field AS "text_field"
FROM table
WHERE text_field LIKE 'abc%'
GROUP BY text_field"#;
    assert_eq!(query, expected);
}

#[test]
fn string_like_contains() {
    let q = ExtendedQueries {
        queries: vec![ExtendedQuery {
            query: Query {
                metrics: vec![],
                drilldown: vec![Drilldown::with_field("text_field")],
                filters: vec![Filter {
                    field: Some("text_field".to_string()),
                    kind: FilterKind::Contains("abc".to_owned()),
                    negate: false,
                }],
                source: None,
                sort: vec![],
                columns: vec![],
                limit: None,
                totals: false,
            },
            source_fields: Fields::from([("text_field".to_owned(), DataType::Text)]),
        }],
    };
    let query = build_sql(&q, "table", "is_totals");
    let expected = r#"SELECT text_field AS "text_field"
FROM table
WHERE text_field LIKE '%abc%'
GROUP BY text_field"#;
    assert_eq!(query, expected);
}

#[test]
fn string_like_escape() {
    let q = ExtendedQueries {
        queries: vec![ExtendedQuery {
            query: Query {
                metrics: vec![],
                drilldown: vec![Drilldown::with_field("text_field")],
                filters: vec![Filter {
                    field: Some("text_field".to_string()),
                    kind: FilterKind::Contains("a%b%_d[q-e]c".to_owned()),
                    negate: false,
                }],
                source: None,
                sort: vec![],
                columns: vec![],
                limit: None,
                totals: false,
            },
            source_fields: Fields::from([("text_field".to_owned(), DataType::Text)]),
        }],
    };
    let query = build_sql(&q, "table", "is_totals");
    let expected = r#"SELECT text_field AS "text_field"
FROM table
WHERE text_field LIKE '%a[%]b[%][_]d[[]q-e]c%'
GROUP BY text_field"#;
    assert_eq!(query, expected);
}
