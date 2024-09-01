use std::collections::HashMap;

use lib::{
    query::{
        Direction, Drilldown, Filter, FilterKind, FilterValue, Metric, MetricOp, Nulls, Query, Sort,
    },
    validate::{ExtendedQueries, ExtendedQuery},
};

const DEF_SQL_CAP: usize = 2048;

pub(super) struct Builder {
    /// The built SQL query.
    sql: String,
    /// Counter used to give unique names to CTEs/subqueries.
    subquery_counter: u32,
}

#[derive(Debug)]
pub(super) struct SQLQuery {
    pub query: String,
    pub totals_column: Option<TotalsColumn>,
}

/// A way to hide implementation details from the user of the SQL Builder.
#[derive(Debug, Clone)]
#[cfg_attr(test, derive(PartialEq))]
pub(super) struct TotalsColumn {
    /// This will always be 0 as the GROUPING_ID column will be inserted before
    /// any other column.
    pub index: usize,
    /// The value that non-total rows will have for the totals column.
    /// It's simpler to pass 0 here instead of calculating the GROUP_ID value
    /// for the totals row.
    pub not_value: i64,
}

impl Builder {
    pub(super) fn new() -> Builder {
        Builder {
            sql: String::with_capacity(DEF_SQL_CAP),
            subquery_counter: 0,
        }
    }

    /// Returns the full query string with embedded values, no parameters.
    pub(super) fn build(mut self, extended_queries: &ExtendedQueries, table: &str) -> SQLQuery {
        assert!(!extended_queries.queries.is_empty());

        // In case this builder has been used previously.
        self.sql.clear();

        let (main_query, subqueries) = extended_queries.queries.split_last().unwrap();

        let main_source_name = if !subqueries.is_empty() {
            // Add all the subqueries as CTEs.
            self.add_cte_list(subqueries, table)
        } else {
            table.to_owned()
        };

        // Add the main query respecting requested order of columns if any.
        self.add_query(&main_query.query, main_source_name, true);

        SQLQuery {
            query: self.sql,
            totals_column: totals_column(&main_query.query),
        }
    }

    /// Returns the name of the last added CTE.
    fn add_cte_list(&mut self, subqueries: &[ExtendedQuery], table: &str) -> String {
        assert!(!subqueries.is_empty());

        self.sql.push_str("WITH ");

        let mut source_name = table.to_owned();

        let mut subquery_iter = subqueries.iter();

        source_name = self.add_cte(&subquery_iter.next().unwrap().query, source_name);

        for subquery in subquery_iter {
            self.sql.push_str(",");
            source_name = self.add_cte(&subquery.query, source_name);
        }

        source_name
    }

    /// Returns the name of the added CTE.
    fn add_cte(&mut self, query: &Query, source_name: String) -> String {
        let subquery_name = self.next_subquery_name();

        self.sql.push_str(&subquery_name);
        self.sql.push_str(" AS(");
        // Column order doesn't matter for CTEs.
        self.add_query(query, source_name, false);
        self.sql.push(')');

        subquery_name
    }

    fn add_query(&mut self, query: &Query, source_name: String, order_columns: bool) {
        self.sql.push_str("SELECT ");
        self.add_select_columns(query, order_columns);

        self.sql.push_str("\nFROM ");
        self.sql.push_str(&source_name);

        if !query.filters.is_empty() {
            self.sql.push_str("\nWHERE ");
            self.add_filters(&query.filters, FilterSeparator::And);
        }

        self.add_group_by(query);

        self.add_order_by(&query.sort);

        if let Some(limit) = query.limit {
            self.sql.push_str("\nLIMIT ");
            self.sql.push_str(limit.to_string().as_str());
        }
    }

    /// Add the list of drilldown and metric names.
    /// If `order` will order them according to query.columns if any.
    /// When `order` any columns outside query.columns will be appended
    /// drilldown first, metrics second.
    fn add_select_columns(&mut self, query: &Query, order: bool) {
        let add_grouping = should_add_grouping_sets(query);
        if add_grouping {
            self.add_grouping_id(&query.drilldown);
        }

        if query.columns.is_empty() || !order {
            self.add_select_drilldowns(&query.drilldown, !add_grouping);
            self.add_metrics(&query.metrics, !add_grouping && query.drilldown.is_empty());
        } else {
            let mut columns = get_ordered_columns(query);
            let is_first_column = !add_grouping;
            if is_first_column {
                if let Some(column) = columns.next() {
                    self.add_column(column);
                }
            }

            for column in columns {
                self.sql.push(',');
                self.add_column(column);
            }
        }
    }

    fn add_grouping_id(&mut self, drilldowns: &[Drilldown]) {
        assert!(!drilldowns.is_empty());

        self.sql.push_str("GROUPING_ID(");

        let mut drilldown_iter = drilldowns.iter();

        self.sql.push_str(&drilldown_iter.next().unwrap().field);

        for drilldown in drilldown_iter {
            self.sql.push(',');
            self.sql.push_str(&drilldown.field);
        }

        self.sql.push_str(")");
    }

    fn add_column<'c>(&mut self, column: Column<'c>) {
        match column {
            Column::Drilldown(drilldown) => self.add_select_drilldown(drilldown),
            Column::Metric(metric) => self.add_metric(metric),
        }
    }

    /// Considering that metrics must be listed after drilldown, the list ends
    /// with a comma.
    fn add_select_drilldowns(&mut self, fields: &[Drilldown], is_first_column: bool) {
        let mut fields_iter = fields.iter();
        if is_first_column {
            if let Some(field) = fields_iter.next() {
                self.add_select_drilldown(field);
            }
        }
        for field in fields_iter {
            self.sql.push(',');
            self.add_select_drilldown(field);
        }
    }

    fn add_select_drilldown(&mut self, drilldown: &Drilldown) {
        self.sql.push_str(&drilldown.field);
        self.sql.push_str(" AS ");
        self.sql.push_str(drilldown.final_name());
    }

    fn add_metrics(&mut self, metrics: &[Metric], is_first_column: bool) {
        let mut metric_iter = metrics.iter();
        if is_first_column {
            if let Some(metric) = metric_iter.next() {
                self.add_metric(metric);
            }
        }
        for metric in metric_iter {
            self.sql.push(',');
            self.add_metric(metric);
        }
    }

    fn add_metric(&mut self, metric: &Metric) {
        use MetricOp::*;

        match &metric.op {
            Avg { field } => self.add_agg_fn("AVG", &metric.filters, field),
            Max { field } => self.add_agg_fn("MAX", &metric.filters, field),
            Min { field } => self.add_agg_fn("MIN", &metric.filters, field),

            Sum { fields } => {
                assert!(!fields.is_empty());

                self.sql.push_str("SUM(");

                if metric.filters.is_empty() {
                    self.add_fields(fields, '+');
                } else {
                    // Filters => CASE.
                    self.add_case_filters(&metric.filters);
                    self.add_fields(fields, '+');
                    self.add_case_end();
                }
            }

            Count {
                approximate,
                distinct_on,
            } => {
                if distinct_on.is_empty() {
                    self.sql.push_str("COUNT(");

                    if metric.filters.is_empty() {
                        self.sql.push('*');
                    } else {
                        self.add_case_field(&metric.filters, "1");
                    }
                } else {
                    if *approximate {
                        self.sql.push_str("APPROX_COUNT_DISTINCT(");
                    } else {
                        self.sql.push_str("COUNT(DISTINCT ");
                    }

                    if metric.filters.is_empty() {
                        // APPROX_COUNT_DISTINCT only accepts fields as the first
                        // argument, so we must surround them with () in case there are
                        // multiple.
                        // For COUNT(DISTINCT it doesn't make a difference.
                        self.add_fields_surround(&distinct_on, ',');
                    } else {
                        // When using CASE with multiple fields the fields must be surrounded by ().
                        // For single fields it doesn't make a difference.
                        self.add_case_filters(&metric.filters);
                        self.add_fields_surround(&distinct_on, ',');
                        self.add_case_end();
                    }
                }
            }

            Quantile { field, fraction } => {
                // Spark names it "percentile", but it's practically quantile.
                // https://spark.apache.org/docs/latest/api/sql/#percentile
                self.add_agg_fn("PERCENTILE", &metric.filters, field);

                // Add the fraction/"percentage" argument.
                self.sql.push(',');
                self.sql.push_str(fraction.to_string().as_str());
            }

            First { .. } | Last { .. } | Nth { .. } | ArrayAgg { .. } | StringAgg { .. } => {
                unimplemented!()
            }
        }

        self.sql.push_str(") AS ");
        self.sql.push_str(metric.final_name().as_ref());
    }

    fn add_agg_fn(&mut self, fn_name: &str, filters: &[Filter], field: &str) {
        self.sql.push_str(fn_name);
        self.sql.push('(');

        if filters.is_empty() {
            self.sql.push_str(field);
        } else {
            self.add_case_field(filters, field);
        }
    }

    fn add_case_field(&mut self, filters: &[Filter], field: &str) {
        self.add_case_filters(filters);
        self.sql.push_str(field);
        self.add_case_end();
    }

    fn add_case_filters(&mut self, filters: &[Filter]) {
        self.sql.push_str("CASE WHEN ");
        self.add_filters(filters, FilterSeparator::And);
        self.sql.push_str(" THEN ");
    }

    fn add_case_end(&mut self) {
        self.sql.push_str(" END");
    }

    fn add_fields_surround(&mut self, fields: &[String], separator: char) {
        self.sql.push('(');
        self.add_fields(fields, separator);
        self.sql.push(')');
    }

    fn add_fields(&mut self, fields: &[String], separator: char) {
        assert!(!fields.is_empty());

        let mut field_iter = fields.iter();

        // Add the first without a separator.
        self.sql.push_str(field_iter.next().unwrap());

        // Add the rest with separators.
        for field in field_iter {
            self.sql.push(separator);
            self.sql.push_str(field);
        }
    }

    fn add_filters(&mut self, filters: &[Filter], separator: FilterSeparator) {
        assert!(!filters.is_empty());

        let mut filter_iter = filters.iter();

        self.add_filter(filter_iter.next().unwrap());

        let separator = separator.as_str();
        for filter in filter_iter {
            self.sql.push_str(separator);
            self.add_filter(filter);
        }
    }

    fn add_filter(&mut self, filter: &Filter) {
        use FilterKind::*;

        match &filter.kind {
            Equal(value) => {
                self.sql.push_str(filter.field.as_ref().unwrap());

                if value.is_null() {
                    self.add_is_null(filter.negate);
                } else {
                    if filter.negate {
                        self.sql.push('!');
                    }
                    self.sql.push('=');
                    self.add_filter_value(&value);
                }
            }

            In(values) => {
                // NULL being special we need to know beforehand if it is found
                // in the value list. Depending on that we will generate the SQL:
                // In(val) => field IN(val)
                // In(val, null) => (field IN(val) OR field IS NULL)
                // Not In(val) => (NOT field IN(val) OR field IS NULL)
                // Not In(val, null) => NOT(field IN(val) OR field IS NULL)
                // In(null) => field IS NULL
                // Not In(null) => field IS NOT NULL

                let mut contain_null = false;
                let mut non_null_values: Vec<&FilterValue> = Vec::with_capacity(values.len());
                for value in values.iter() {
                    if value.is_null() {
                        contain_null = true;
                    } else {
                        non_null_values.push(value);
                    }
                }

                let field_name = filter.field.as_ref().unwrap();

                if non_null_values.is_empty() {
                    // Since values can't be empty there must at least be null values.
                    assert!(contain_null);

                    // If values only contain null this practically turns into
                    // Equal:
                    // In(null) => field IS NULL
                    // Not In(null) => field IS NOT NULL
                    self.sql.push_str(field_name);
                    self.add_is_null(filter.negate);
                } else {
                    let mut or_is_null = true;

                    if filter.negate {
                        if contain_null {
                            // Not In(val, null) => NOT(field IN(val) OR field IS NULL)
                            self.sql.push_str("NOT(");
                        } else {
                            // Not In(val) => (NOT field IN(val) OR field IS NULL)
                            self.sql.push_str("(NOT ");
                        }
                    } else if contain_null {
                        // In(val, null) => (field IN(val) OR field IS NULL)
                        self.sql.push('(');
                    } else {
                        // In(val) => field IN(val)
                        or_is_null = false;
                    }

                    self.sql.push_str(field_name);
                    self.sql.push_str(" IN(");
                    self.add_filter_values(&non_null_values);
                    self.sql.push(')');

                    if or_is_null {
                        self.sql.push_str(" OR ");
                        self.sql.push_str(field_name);
                        self.sql.push_str(" IS NULL)");
                    }
                }
            }

            Lt(value) => self.add_comparison_filter(filter, value, "<"),
            Lte(value) => self.add_comparison_filter(filter, value, "<="),
            Gt(value) => self.add_comparison_filter(filter, value, ">"),
            Gte(value) => self.add_comparison_filter(filter, value, ">="),

            Range([lower_end, upper_end]) => {
                // field [NOT] BETWEEN lower_end AND upper_end

                self.sql.push_str(filter.field.as_ref().unwrap());
                if filter.negate {
                    self.sql.push_str(" NOT");
                }
                self.sql.push_str(" BETWEEN ");
                self.add_filter_value(lower_end);
                self.sql.push_str(" AND ");
                self.add_filter_value(upper_end);
            }

            StartsWith(pattern) => self.add_ilike_filter(filter, pattern, false),
            Contains(pattern) => self.add_ilike_filter(filter, pattern, true),

            And(filters) => {
                self.add_combinator_filter(filter.negate, filters, FilterSeparator::And);
            }
            Or(filters) => {
                self.add_combinator_filter(filter.negate, filters, FilterSeparator::Or);
            }
        }
    }

    fn add_combinator_filter(
        &mut self,
        negate: bool,
        subfilters: &[Filter],
        separator: FilterSeparator,
    ) {
        if negate {
            self.sql.push_str("NOT");
        }

        self.sql.push('(');
        self.add_filters(subfilters, separator);
        self.sql.push(')');
    }

    fn add_comparison_filter(&mut self, filter: &Filter, value: &FilterValue, comparator: &str) {
        if filter.negate {
            self.sql.push_str("NOT ");
        }

        self.sql.push_str(filter.field.as_ref().unwrap());
        self.sql.push_str(comparator);
        self.add_filter_value(value);
    }

    fn add_ilike_filter(&mut self, filter: &Filter, pattern: &str, contains: bool) {
        // field [NOT] ILIKE "[%]<s>%"

        self.sql.push_str(filter.field.as_ref().unwrap());

        if filter.negate {
            self.sql.push_str(" NOT");
        }

        self.sql.push_str(" ILIKE \"");
        if contains {
            self.sql.push('%');
        }

        self.sql.push_str(pattern);
        self.sql.push_str("%\"");
    }

    fn add_filter_values(&mut self, values: &[&FilterValue]) {
        let mut value_iter = values.iter();
        if let Some(value) = value_iter.next() {
            self.add_filter_value(value);
        }
        for value in value_iter {
            self.sql.push(',');
            self.add_filter_value(value);
        }
    }

    fn add_filter_value(&mut self, value: &FilterValue) {
        use FilterValue::*;

        match value {
            Null => unreachable!("Filter NULL values must be handled separately."),
            Text(t) => {
                self.sql.push('"');
                self.sql.push_str(t);
                self.sql.push('"');
            }
            Number(n) => self.sql.push_str(n.to_string().as_str()),
            Boolean(b) => self.sql.push_str(if *b { "true" } else { "false" }),
        }
    }

    fn add_is_null(&mut self, negate: bool) {
        self.sql.push_str(" IS");
        if negate {
            self.sql.push_str(" NOT");
        }
        self.sql.push_str(" NULL");
    }

    fn add_group_by(&mut self, query: &Query) {
        if query.drilldown.is_empty() {
            return;
        }

        self.sql.push_str("\nGROUP BY ");

        if should_add_grouping_sets(query) {
            self.sql.push_str("GROUPING SETS((");
        }

        let mut drilldown_iter = query.drilldown.iter();

        self.sql.push_str(&drilldown_iter.next().unwrap().field);

        for drilldown in drilldown_iter {
            self.sql.push(',');
            self.sql.push_str(&drilldown.field);
        }

        if should_add_grouping_sets(query) {
            self.sql.push_str("),())");
        }
    }

    fn add_order_by(&mut self, sorts: &[Sort]) {
        if sorts.is_empty() {
            return;
        }

        self.sql.push_str("\nORDER BY ");

        let mut sort_iter = sorts.iter();

        self.add_sort(sort_iter.next().unwrap());

        for sort in sort_iter {
            self.sql.push(',');
            self.add_sort(sort);
        }
    }

    fn add_sort(&mut self, sort: &Sort) {
        self.sql.push_str(sort.field.as_str());

        use Direction::*;
        match sort.direction {
            Asc => self.sql.push_str(" ASC"),
            Desc => self.sql.push_str(" DESC"),
        }

        self.sql.push_str(" NULLS ");

        use Nulls::*;
        match sort.nulls {
            First => self.sql.push_str("FIRST"),
            Last => self.sql.push_str("LAST"),
        }
    }

    fn next_subquery_name(&mut self) -> String {
        let name = format!("subquery_{}", self.subquery_counter);

        self.subquery_counter += 1;

        name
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

/// Column used for ordering drilldown and metrics based on query columns.
#[derive(Debug, Clone)]
enum Column<'c> {
    Drilldown(&'c Drilldown),
    Metric(&'c Metric),
}

fn get_ordered_columns<'q>(query: &'q Query) -> impl Iterator<Item = Column<'q>> {
    assert!(!query.columns.is_empty());

    // Index column positions by name.
    let mut index: HashMap<&str, usize> = query
        .columns
        .iter()
        .enumerate()
        .map(|(i, name)| (name.as_str(), i))
        .collect();

    let final_columns_len = query.drilldown.len() + query.metrics.len();

    let mut ordered_columns: Vec<Option<Column<'q>>> = Vec::with_capacity(final_columns_len);

    // Prepare insertion of defined columns.
    ordered_columns.resize(query.columns.len(), None);

    // Insert each drilldown either in it's place defined in query.columns or at the
    // end of the list.
    for drilldown in query.drilldown.iter() {
        let name = drilldown.final_name();
        let column = Some(Column::Drilldown(drilldown));

        if let Some(i) = index.remove(name) {
            ordered_columns[i] = column;
        } else {
            ordered_columns.push(column);
        }
    }

    // Same for metrics.
    for metric in query.metrics.iter() {
        let name = metric.final_name();
        let column = Some(Column::Metric(metric));

        if let Some(i) = index.remove(name.as_ref()) {
            ordered_columns[i] = column;
        } else {
            ordered_columns.push(column);
        }
    }

    // We should have exactly drilldown len + metrics len columns.
    assert_eq!(ordered_columns.len(), final_columns_len);
    // All defined columns should have been metrics or drilldowns which would
    // leave index empty.
    assert!(index.is_empty());

    // Remove the Option layer.
    ordered_columns.into_iter().map(Option::unwrap)
}

fn totals_column(query: &Query) -> Option<TotalsColumn> {
    if should_add_grouping_sets(query) {
        Some(TotalsColumn {
            index: 0,
            not_value: 0,
        })
    } else {
        None
    }
}

/// Grouping sets should be added when totals is true and drilldowns is not
/// empty.
/// If drilldowns is empty the only returned row will always contain totals.
fn should_add_grouping_sets(query: &Query) -> bool {
    query.totals && !query.drilldown.is_empty()
}

#[cfg(test)]
mod test;
