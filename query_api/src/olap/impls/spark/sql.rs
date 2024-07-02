use chrono::format;
use lib::validate::{ExtendedQueries, ExtendedQuery};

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

        let main_source = if !subqueries.is_empty() {
            self.add_cte_list(subqueries, table)
        } else {
            table.to_owned()
        };

        self.add_query(main_query, main_source);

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
        self.add_query(query, source_name);
        self.sql.push_str("\n");

        subquery_name
    }

    fn add_query(&mut self, query: &ExtendedQuery, source_name: String) {
        unimplemented!()
    }

    fn next_subquery_name(&mut self) -> String {
        let name = format!("subquery_{}", self.subquery_counter);

        self.subquery_counter += 1;

        name
    }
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
}
