use std::collections::HashMap;

use lib::query::{Direction, Drilldown, Filter, FilterKind, FilterValue, Metric, MetricOp, Sort};
use lib::validate::{ExtendedQueries, ExtendedQuery, Fields};

pub fn build_sql(
    extended_queries: &ExtendedQueries,
    table: &str,
    totals_column_identifier: &str,
) -> String {
    QueryBuilder::build(extended_queries, table, totals_column_identifier)
}

const DEFAULT_SQL_STRING_CAPACITY: usize = 1024;

struct QueryBuilder {
    pub sql: String,
    /// Used to give unique names to subqueries (CTEs).
    subquery_counter: u32,
    totals_column_identifier: String,
}

impl QueryBuilder {
    fn new(totals_column_identifier: String) -> Self {
        QueryBuilder {
            sql: String::with_capacity(DEFAULT_SQL_STRING_CAPACITY),
            subquery_counter: 1,
            totals_column_identifier,
        }
    }

    pub fn build(
        extended_queries: &ExtendedQueries,
        table: &str,
        totals_column_identifier: &str,
    ) -> String {
        let mut b = Self::new(totals_column_identifier.to_owned());
        if let Some((main_query, subqueries)) = extended_queries.queries.split_last() {
            let last_cte_name = b.add_cte_list(subqueries, table);

            let source_name = last_cte_name.unwrap_or_else(|| table.to_owned());

            // column order is relevant
            b.add_query(main_query, source_name, true);
        }

        b.sql
    }

    fn add_cte_list(&mut self, subqueries: &[ExtendedQuery], table: &str) -> Option<String> {
        // stop if no subqueries
        if subqueries.is_empty() {
            return None;
        }

        self.sql.push_str("WITH\n");

        // first source is the schema table
        let mut source_name = table.to_owned();

        let mut subqueries = subqueries.iter();

        // add the innermost subquery with schema table as source and no comma
        if let Some(subquery) = subqueries.next() {
            source_name = self.add_cte(subquery, source_name);
        }

        // add the rest of the subqueries, each with the previous subquery as
        // source
        for subquery in subqueries {
            self.sql.push_str(",\n");

            source_name = self.add_cte(subquery, source_name);
        }

        self.sql.push('\n');

        Some(source_name)
    }

    fn add_cte(&mut self, extended_query: &ExtendedQuery, source_name: String) -> String {
        let subquery_name = self.subquery_name();

        self.sql.push_str(&subquery_name);

        self.sql.push_str(" AS (\n");

        // CTEs don't need columns to be ordered
        self.add_query(extended_query, source_name, false);

        self.sql.push_str("\n)");

        subquery_name
    }

    fn add_query(
        &mut self,
        extended_query: &ExtendedQuery,
        source_name: String,
        with_column_order: bool,
    ) {
        let query = &extended_query.query;

        self.sql.push_str("SELECT ");

        // SELECT top (n)
        // LIMIT does not exist in T-SQL
        // OFFSET FETCH is not supported in azure DW
        // https://docs.microsoft.com/en-us/sql/t-sql/queries/select-order-by-clause-transact-sql?view=azure-sqldw-latest
        self.add_top(query.limit);

        // select items
        self.add_columns(extended_query, with_column_order, query.totals);

        // insert source table name
        self.add_from(&source_name);

        // where (filters)
        self.add_filters_where(&query.filters, &extended_query.source_fields);

        // group by
        self.add_drilldown_group_by(&query.drilldown, query.totals);

        // order by
        self.add_sort_fields(&query.sort);
    }

    fn add_columns(&mut self, extended_query: &ExtendedQuery, with_order: bool, with_totals: bool) {
        if with_totals && !extended_query.query.drilldown.is_empty() {
            // add a boolean GROUPING_ID(col1, col2) != 0 AS is_totals so that we can differentiate
            // the totals row
            self.sql.push_str("CAST(CASE WHEN GROUPING_ID(");
            self.add_drilldown_fields(&extended_query.query.drilldown);
            self.sql.push_str(") != 0 THEN 1 ELSE 0 END AS bit) AS ");
            self.sql.push_str(&self.totals_column_identifier);
        } else if extended_query.query.drilldown.is_empty() {
            // if no drilldown, mark the only row returned as the totals row
            self.sql.push_str("CAST(1 AS bit) AS ");
            self.sql.push_str(&self.totals_column_identifier);
        }

        // if column order not provided or ignored, just add drilldown, then
        // metrics
        if extended_query.query.columns.is_empty() || !with_order {
            self.add_drilldown_list_select(&extended_query.query.drilldown, !with_totals);
            self.add_metrics(
                &extended_query.query.metrics,
                &extended_query.source_fields,
                false,
            );

            return;
        }

        let query = &extended_query.query;

        // index column positions by name
        let index: HashMap<&str, usize> = query
            .columns
            .iter()
            .enumerate()
            .map(|(i, name)| (name.as_str(), i))
            .collect();

        // create the list of ordered columns with enough room for all columns
        let mut ordered = Vec::with_capacity(query.drilldown.len() + query.metrics.len());

        // insert as many empty items as columns
        ordered.resize(query.columns.len(), None);

        // add drilldown to ordered list
        for drilldown in query.drilldown.iter() {
            let name = drilldown.final_name();
            let column = Some(Column::Drilldown(drilldown));

            if let Some(i) = index.get(name) {
                // insert at index if part of columns list
                ordered[*i] = column;
            } else {
                // otherwise add to end of ordered list
                ordered.push(column)
            }
        }

        // add metrics to ordered list;
        // same as drilldown
        for metric in query.metrics.iter() {
            let name = metric.final_name();
            let column = Some(Column::Metric(metric));

            if let Some(i) = index.get(name.as_ref()) {
                ordered[*i] = column;
            } else {
                ordered.push(column);
            }
        }

        let mut columns = ordered.iter().flatten();

        if let Some(column) = columns.next() {
            self.add_column(column, &extended_query.source_fields);
        }

        for column in columns {
            self.sql.push_str(", ");
            self.add_column(column, &extended_query.source_fields);
        }
    }

    fn add_column(&mut self, column: &Column, source_fields: &Fields) {
        match column {
            Column::Drilldown(drilldown) => self.add_drilldown_select(drilldown),
            Column::Metric(metric) => self.add_metric(metric, source_fields),
        }
    }

    fn add_metrics(&mut self, metrics: &[Metric], source_fields: &Fields, is_first_column: bool) {
        let mut metrics = metrics.iter();

        if is_first_column {
            if let Some(metric) = metrics.next() {
                self.add_metric(metric, source_fields);
            }
        }

        for metric in metrics {
            self.sql.push_str(", ");
            self.add_metric(metric, source_fields);
        }
    }

    fn add_metric(&mut self, metric: &Metric, source_fields: &Fields) {
        use MetricOp::*;

        match &metric.op {
            Sum { fields } => {
                self.add_agg_fn_name(metric, "sum", false, source_fields);
                self.add_metric_fields(fields, '+');
            }

            Avg { field } => {
                self.add_agg_fn_name(metric, "avg", false, source_fields);
                self.sql.push_str(field);
            }

            Max { field } => {
                self.add_agg_fn_name(metric, "max", false, source_fields);
                self.sql.push_str(field);
            }

            Min { field } => {
                self.add_agg_fn_name(metric, "min", false, source_fields);
                self.sql.push_str(field);
            }

            Count {
                approximate,
                distinct_on,
            } => {
                if distinct_on.is_empty() {
                    self.add_agg_fn_name(metric, "count_big", false, source_fields);
                    // without filters: count(*)
                    // with filters: count(case when *filters* then 1 end)
                    self.sql
                        .push(if metric.filters.is_empty() { '*' } else { '1' });
                } else {
                    if *approximate {
                        self.add_agg_fn_name(metric, "approx_count_distinct", false, source_fields);
                    } else {
                        self.add_agg_fn_name(metric, "count_big", true, source_fields);
                    }
                    if distinct_on.len() == 1 {
                        self.add_metric_fields(distinct_on, ',');
                    } else {
                        // T-SQL does not support count(distinct col1, col2)
                        // so turn this into a count(distinct concat(col1, col2)) to
                        // count the unique combinations of the concatenated strings
                        // FIXME: should do the concatenation only if at least 1 column is not null
                        // to avoid counting the null item
                        // so temporarily add an extra filter col1 IS NOT NULL OR col2 IS NOT NULL
                        self.sql.push_str("CONCAT(");
                        self.add_metric_fields(distinct_on, ',');
                        self.sql.push(')');
                    }
                }
            }

            Quantile { field, fraction } => {
                // FIXME: percentile
                self.add_agg_fn_name(metric, "quantile", false, source_fields);

                // in Clickhouse, parameters to aggregate functions must be
                // literals, so we can't add the fraction as a parameter;
                self.sql.push_str(&fraction.to_string());

                self.sql.push_str(")(");
                self.sql.push_str(field);
                unimplemented!()
            }

            First { .. } | Last { .. } | Nth { .. } | ArrayAgg { .. } | StringAgg { .. } => {
                unimplemented!()
            }
        }

        if !metric.filters.is_empty() {
            self.sql.push_str(" END");
            // self.add_filters(&metric.filters, source_fields, FilterSeparator::And);
        }

        self.sql.push_str(") AS \"");

        // add the alias
        // params don't work for aliases, so we need to add them directly
        // FIXME: MITIGATE SQL INJECTION

        self.sql.push_str(metric.final_name().as_ref());

        self.sql.push('"');
    }

    fn add_agg_fn_name(
        &mut self,
        metric: &Metric,
        agg_fn: &str,
        distinct: bool,
        source_fields: &Fields,
    ) {
        // count(*)
        // count(case when *filters* then 1 end)
        // count(distinct concat(col1,col2))
        // count(distinct case when *filters* then concat(col1,col2) end)
        // sum(col1+col2)
        // sum(case when *filters* then col1+col2 end)

        // agg func enter: count(
        //      distinct
        //          filters enter:  CASE WHEN *filters* THEN
        //              fields enter:   concat(col1, col2)
        //          filters exit: END
        // agg func exit: )

        self.sql.push_str(agg_fn);
        self.sql.push('(');
        if distinct {
            self.sql.push_str("DISTINCT ");
        }

        if !metric.filters.is_empty() {
            self.sql.push_str("CASE WHEN ");
            self.add_filters(&metric.filters, source_fields, FilterSeparator::And);
            self.sql.push_str(" THEN ");
        }
    }

    fn add_metric_fields(&mut self, fields: &[String], separator: char) {
        let mut fields = fields.iter();

        // add the first field without separator
        if let Some(field) = fields.next() {
            self.sql.push_str(field);
        }

        // add the remaining fields with separator between them
        for field in fields {
            self.sql.push(separator);
            self.sql.push_str(field);
        }
    }

    fn add_drilldown_list_select(&mut self, drilldowns: &[Drilldown], is_first_column: bool) {
        let mut drilldowns = drilldowns.iter();

        if is_first_column {
            if let Some(drilldown) = drilldowns.next() {
                self.add_drilldown_select(drilldown);
            }
        }

        for drilldown in drilldowns {
            self.sql.push_str(", ");
            self.add_drilldown_select(drilldown);
        }
    }

    fn add_drilldown_select(&mut self, drilldown: &Drilldown) {
        self.sql.push_str(&drilldown.field);
        // FIXME: MITIGATE SQL INJECTION
        self.sql.push_str(" AS \"");
        self.sql.push_str(drilldown.final_name().as_ref());
        self.sql.push('"');
    }

    fn add_drilldown_fields(&mut self, drilldowns: &[Drilldown]) {
        let mut drilldowns = drilldowns.iter();

        // insert first one without a leading comma
        if let Some(drilldown) = drilldowns.next() {
            self.sql.push_str(&drilldown.field);
        }

        for drilldown in drilldowns {
            self.sql.push_str(", ");
            self.sql.push_str(&drilldown.field);
        }
    }

    fn add_drilldown_group_by(&mut self, drilldowns: &[Drilldown], with_totals: bool) {
        if drilldowns.is_empty() {
            return;
        }

        self.sql.push_str("\nGROUP BY ");

        if with_totals {
            // add a GROUP BY ROLLUP ((col1, col2, ...))
            // which gives back an additional row with the totals
            self.sql.push_str("ROLLUP ((")
        }

        self.add_drilldown_fields(drilldowns);

        if with_totals {
            self.sql.push_str("))")
        }
    }

    fn add_filters_where(&mut self, filters: &[Filter], source_fields: &Fields) {
        if !filters.is_empty() {
            self.sql.push_str("\nWHERE ");
            self.add_filters(filters, source_fields, FilterSeparator::And);
        }
    }

    fn add_filters(
        &mut self,
        filters: &[Filter],
        source_fields: &Fields,
        separator: FilterSeparator,
    ) {
        let mut filters = filters.iter();

        if let Some(filter) = filters.next() {
            self.add_filter(filter, source_fields);
        }

        for filter in filters {
            self.sql.push_str(separator.as_str());
            self.add_filter(filter, source_fields)
        }
    }

    fn add_filter(&mut self, filter: &Filter, source_fields: &Fields) {
        match &filter.kind {
            FilterKind::And(filters) => {
                self.add_combinator_filter(filter, filters, source_fields, FilterSeparator::And);
            }

            FilterKind::Or(filters) => {
                self.add_combinator_filter(filter, filters, source_fields, FilterSeparator::Or);
            }

            FilterKind::Equal(value) => {
                if let Some(field) = filter.field.as_ref() {
                    // do we want to double quote the column name?
                    self.sql.push_str(field);

                    // comparing to NULL is done using `IS [NOT] NULL`, not `=`
                    if value.is_null() {
                        self.sql.push_str(" IS");

                        if filter.negate {
                            self.sql.push_str(" NOT");
                        }

                        self.sql.push_str(" NULL")
                    } else {
                        self.sql.push(' ');
                        if filter.negate {
                            self.sql.push('!');
                        }

                        self.sql.push_str("= ");

                        self.sql.push_str(&Self::value_string(value));
                    }
                }
            }

            FilterKind::In(values) => {
                if let Some(field) = filter.field.as_ref() {
                    self.sql.push_str(field);

                    if filter.negate {
                        self.sql.push_str(" NOT");
                    }

                    self.sql.push_str(" IN (");

                    let mut values = values.iter();

                    if let Some(value) = values.next() {
                        self.sql.push_str(&Self::value_string(value));
                    }

                    for value in values {
                        self.sql.push_str(", ");
                        self.sql.push_str(&Self::value_string(value));
                    }

                    self.sql.push(')');
                }
            }

            FilterKind::Lt(value) => {
                self.add_comparison_filter(filter, value, "<");
            }

            FilterKind::Lte(value) => {
                self.add_comparison_filter(filter, value, "<=");
            }

            FilterKind::Gt(value) => {
                self.add_comparison_filter(filter, value, ">");
            }

            FilterKind::Gte(value) => {
                self.add_comparison_filter(filter, value, ">=");
            }

            FilterKind::Range([low_value, high_value]) => {
                if let Some(field) = &filter.field {
                    self.sql.push_str(field);
                    self.sql.push(' ');
                    if filter.negate {
                        self.sql.push_str("NOT ");
                    }
                    self.sql.push_str(" BETWEEN ");
                    self.sql.push_str(&Self::value_string(low_value));
                    self.sql.push_str(" AND ");
                    self.sql.push_str(&Self::value_string(high_value));
                }
            }

            FilterKind::StartsWith(s) => self.add_string_like_filter(filter, &s, false),

            FilterKind::Contains(s) => self.add_string_like_filter(filter, &s, true),
        }
    }

    fn add_comparison_filter(
        &mut self,
        filter: &Filter,
        value: &FilterValue,
        // source_fields: &Fields,
        comparator: &str,
    ) {
        if let Some(field) = filter.field.as_ref() {
            if filter.negate {
                self.sql.push_str("NOT ")
            }
            self.sql.push_str(field);
            self.sql.push(' ');
            self.sql.push_str(comparator);
            self.sql.push(' ');
            self.sql.push_str(&Self::value_string(value));
        }
    }

    fn add_string_like_filter(&mut self, filter: &Filter, value: &str, contains: bool) {
        if let Some(field) = &filter.field {
            self.sql.push_str(field);
            self.sql.push(' ');
            if filter.negate {
                self.sql.push_str("NOT ");
            }
            self.sql.push_str("LIKE ");
            self.sql.push('\'');
            if contains {
                self.sql.push('%');
            }
            // escape any %, _, and [ in the string by enclosing with []
            // https://docs.microsoft.com/en-us/sql/t-sql/language-elements/like-transact-sql?view=sql-server-ver16#using-wildcard-characters-as-literals
            self.sql.push_str(
                &(value
                    .to_owned()
                    .replace("[", "[[]")
                    .replace("%", "[%]")
                    .replace("_", "[_]")),
            );
            self.sql.push_str("%'");
        }
    }

    fn add_combinator_filter(
        &mut self,
        filter: &Filter,
        subfilters: &[Filter],
        source_fields: &Fields,
        separator: FilterSeparator,
    ) {
        if filter.negate {
            self.sql.push_str("NOT");
        }

        self.sql.push('(');

        self.add_filters(subfilters, source_fields, separator);

        self.sql.push(')');
    }

    fn add_sort_fields(&mut self, sort: &[Sort]) {
        if sort.is_empty() {
            return;
        }

        self.sql.push_str("\nORDER BY ");

        let mut sort = sort.iter();

        if let Some(item) = sort.next() {
            self.add_sort(item);
        }

        for item in sort {
            self.sql.push_str(", ");
            self.add_sort(item);
        }
    }

    fn add_sort(&mut self, sort: &Sort) {
        self.sql.push_str(&sort.field);

        match sort.direction {
            Direction::Asc => self.sql.push_str(" ASC"),
            Direction::Desc => self.sql.push_str(" DESC"),
        }

        // FIXME: NULLS first/last
        // workaround: https://stackoverflow.com/a/42987693/2440380

        // self.sql.push_str(" NULLS ");
        //
        // match sort.nulls {
        //     Nulls::First => self.sql.push_str("FIRST"),
        //     Nulls::Last => self.sql.push_str("LAST"),
        // }
    }

    fn add_top(&mut self, limit: Option<u32>) {
        if let Some(limit) = limit {
            self.sql.push_str("TOP (");
            self.sql.push_str(&limit.to_string());
            self.sql.push_str(") ");
        }
    }

    fn add_from(&mut self, source_name: &str) {
        self.sql.push_str("\nFROM ");
        self.sql.push_str(source_name); //XXX: quote it?
    }

    fn subquery_name(&mut self) -> String {
        format!("subquery_{}", self.subquery_next_id())
    }

    /// Get and increment the subquery counter value.
    fn subquery_next_id(&mut self) -> u32 {
        let id = self.subquery_counter;
        self.subquery_counter += 1;
        id
    }

    fn value_string(value: &FilterValue) -> String {
        match value {
            FilterValue::Boolean(b) => if *b { "1" } else { "0" }.to_string(),
            FilterValue::Text(v) => {
                let mut s = String::with_capacity(v.len() + 2);
                s.push('\'');
                s.push_str(v);
                s.push('\'');
                s
            }
            _ => value.to_string(),
        }
    }
}

enum FilterSeparator {
    And,
    Or,
}

impl FilterSeparator {
    const AND: &'static str = " AND ";
    const OR: &'static str = " OR ";

    fn as_str(&self) -> &str {
        use FilterSeparator::*;

        match self {
            And => Self::AND,
            Or => Self::OR,
        }
    }
}

#[derive(Debug, Clone)]
enum Column<'c> {
    Drilldown(&'c Drilldown),
    Metric(&'c Metric),
}

impl<'c> From<&'c Drilldown> for Column<'c> {
    fn from(drilldown: &'c Drilldown) -> Column<'c> {
        Column::Drilldown(drilldown)
    }
}

impl<'c> From<&'c Metric> for Column<'c> {
    fn from(metric: &'c Metric) -> Column<'c> {
        Column::Metric(metric)
    }
}

#[cfg(test)]
mod test;
