use std::collections::HashMap;

use lib::query::{
    Direction, Drilldown, Filter, FilterKind, FilterValue, Metric, MetricOp, Nulls, Sort,
};

use lib::schema::DataType;
use lib::validate::{ExtendedQueries, ExtendedQuery, Fields};

/// Default capacity for sql query String.
const DEF_SQL_CAP: usize = 1024;

/// Default capacity for query params.
const DEF_PARAM_CAP: usize = 32;

/// SQL query result format.
const FORMAT: &str = "JSON";

const PARSE_DATE_TIME_FN: &str = "parseDateTimeBestEffort(";

/// A struct that contains the SQL query and its params to be sent to
/// Clickhouse.
#[derive(Debug)]
pub struct ClickhouseQuery {
    /// List of query params with name and value.
    pub params: HashMap<String, String>,
    /// The parametric SQL query.
    pub sql: String,
    /// Used to make sure that each filter value param has a unique name.
    filter_counter: u32,
    /// Used to give unique names to subqueries (CTEs).
    subquery_counter: u32,
}

impl ClickhouseQuery {
    fn new() -> ClickhouseQuery {
        ClickhouseQuery {
            params: HashMap::with_capacity(DEF_PARAM_CAP),
            sql: String::with_capacity(DEF_SQL_CAP),
            filter_counter: 0,
            subquery_counter: 0,
        }
    }

    pub fn build(extended_queries: &ExtendedQueries, table: &str) -> ClickhouseQuery {
        let mut ch_query = ClickhouseQuery::new();

        // main query is the last in the list
        if let Some((main_query, subqueries)) = extended_queries.queries.split_last() {
            let last_cte_name = ch_query.add_cte_list(subqueries, table);

            let source_name = last_cte_name.unwrap_or_else(|| table.to_owned());

            // column order is relevant
            ch_query.add_query(main_query, source_name, true);
        }

        ch_query.sql.push_str("\nFORMAT ");
        ch_query.sql.push_str(FORMAT);

        ch_query
    }

    /// Returns the name of the last CTE.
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

    /// Returns the name of the added CTE.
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

        // select items
        self.add_columns(extended_query, with_column_order);

        // insert source table name
        self.add_from(source_name);

        // where (filters)
        self.add_filters_where(&query.filters, &extended_query.source_fields);

        // group by
        self.add_drilldown_group_by(&query.drilldown, query.totals);

        // order by
        self.add_sort_fields(&query.sort);

        // limit
        self.add_limit(query.limit);
    }

    /// Add the metrics and drilldowns to the query.
    ///
    /// If `query.columns` is empty or `with_order` is false, columns will
    /// be built by adding drilldown and then metrics.
    ///
    /// When order is considered, any items that are not part of query `columns`
    /// will be appended to the list, drilldown first, metrics second.
    fn add_columns(&mut self, extended_query: &ExtendedQuery, with_order: bool) {
        // if column order not provided or ignored, just add drilldown, then
        // metrics
        if extended_query.query.columns.is_empty() || !with_order {
            self.add_drilldown_list_select(&extended_query.query.drilldown);
            self.add_metrics(&extended_query.query.metrics, &extended_query.source_fields);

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
            self.sql.push(',');
            self.add_column(column, &extended_query.source_fields);
        }
    }

    fn add_column(&mut self, column: &Column, source_fields: &Fields) {
        match column {
            Column::Drilldown(drilldown) => self.add_drilldown_select(drilldown),
            Column::Metric(metric) => self.add_metric(metric, source_fields),
        }
    }

    /// Add a list of metrics to the sql and params of a Clickhouse query.
    fn add_metrics(&mut self, metrics: &[Metric], source_fields: &Fields) {
        let mut metrics = metrics.iter();

        // add first metric without a leading comma
        if let Some(metric) = metrics.next() {
            self.add_metric(metric, source_fields);
        }

        for metric in metrics {
            self.sql.push(',');

            self.add_metric(metric, source_fields);
        }
    }

    /// Add a metric to the sql and params of a Clickhouse query.
    fn add_metric(&mut self, metric: &Metric, source_fields: &Fields) {
        use MetricOp::*;

        let mut has_args = true;

        match &metric.op {
            Sum { fields } => {
                self.add_agg_fn_name(metric, "sum");
                self.add_metric_fields(fields, '+');
            }

            Avg { field } => {
                self.add_agg_fn_name(metric, "avg");
                self.add_param(
                    &Self::field_name(field),
                    field.clone(),
                    ClickhouseDataType::Identifier,
                    None,
                );
            }

            Max { field } => {
                self.add_agg_fn_name(metric, "max");
                self.add_param(
                    &Self::field_name(field),
                    field.clone(),
                    ClickhouseDataType::Identifier,
                    None,
                );
            }

            Min { field } => {
                self.add_agg_fn_name(metric, "min");
                self.add_param(
                    &Self::field_name(field),
                    field.clone(),
                    ClickhouseDataType::Identifier,
                    None,
                );
            }

            Count {
                approximate: _, // XXX: implement
                distinct_on,
            } => {
                self.add_agg_fn_name(metric, "count");
                if distinct_on.is_empty() {
                    // no need to add '*', clickhouse count() is the same as count(*)
                    has_args = false;
                } else {
                    self.sql.push_str("distinct ");
                    self.add_metric_fields(distinct_on, ',');
                }
            }

            Quantile { field, fraction } => {
                self.add_agg_fn_name(metric, "quantile");

                // in Clickhouse, parameters to aggregate functions must be
                // literals, so we can't add the fraction as a parameter;
                self.sql.push_str(&fraction.to_string());

                self.sql.push_str(")(");

                self.add_param(
                    &Self::field_name(field),
                    field.clone(),
                    ClickhouseDataType::Identifier,
                    None,
                );
            }

            First { .. } | Last { .. } | Nth { .. } | ArrayAgg { .. } | StringAgg { .. } => {
                unimplemented!()
            }
        }

        if !metric.filters.is_empty() {
            if has_args {
                self.sql.push(',');
            }
            self.add_filters(&metric.filters, source_fields, FilterSeparator::And);
        }

        self.sql.push_str(") AS \"");

        // add the alias
        // params don't work for aliases, so we need to add them directly
        // FIXME: MITIGATE SQL INJECTION

        self.sql.push_str(metric.final_name().as_ref());

        self.sql.push('"');
    }

    /// Adds a given aggregate function and appends `If` when metric has filters
    /// followed by `(`.
    fn add_agg_fn_name(&mut self, metric: &Metric, agg_fn: &str) {
        self.sql.push_str(agg_fn);

        if !metric.filters.is_empty() {
            self.sql.push_str("If");
        }

        self.sql.push('(');
    }

    /// Add the list of metric fields to the sql query and parameters.
    fn add_metric_fields(&mut self, fields: &[String], separator: char) {
        let mut fields = fields.iter();

        // add the first field without separator
        if let Some(field) = fields.next() {
            self.add_param(
                &Self::field_name(field),
                field.to_owned(),
                ClickhouseDataType::Identifier,
                None,
            );
        }

        // add the remaining fields with separator between them
        for field in fields {
            self.sql.push(separator);

            self.add_param(
                &Self::field_name(field),
                field.to_owned(),
                ClickhouseDataType::Identifier,
                None,
            );
        }
    }

    /// Add drilldown items to the select list.
    /// Will also add the drilldown fields to the parameter map.
    ///
    /// Because metrics are required and are inserted after drilldowns, a
    /// trailing comma will also be inserted.
    fn add_drilldown_list_select(&mut self, drilldowns: &[Drilldown]) {
        for drilldown in drilldowns {
            self.add_drilldown_select(drilldown);
            self.sql.push(',');
        }
    }

    fn add_drilldown_select(&mut self, drilldown: &Drilldown) {
        let field = drilldown.field.clone();

        self.add_param(
            &Self::field_name(&field),
            field,
            ClickhouseDataType::Identifier,
            None,
        );

        // FIXME: MITIGATE SQL INJECTION

        self.sql.push_str(" AS \"");

        self.sql.push_str(drilldown.final_name().as_ref());

        self.sql.push('"');
    }

    /// Add the `GROUP BY` clause with the drilldown items.
    /// Will not add the drilldown fields to the parameter map because they
    /// should have already been added when adding the drilldowns to the select
    /// items.
    fn add_drilldown_group_by(&mut self, drilldowns: &[Drilldown], with_totals: bool) {
        if drilldowns.is_empty() {
            return;
        }

        self.sql.push_str("\nGROUP BY ");

        let mut drilldowns = drilldowns.iter();

        // insert first one without a leading comma
        if let Some(drilldown) = drilldowns.next() {
            self.add_sql_param(
                &Self::field_name(&drilldown.field),
                ClickhouseDataType::Identifier,
                None,
            );
        }

        for drilldown in drilldowns {
            self.sql.push(',');

            self.add_sql_param(
                &Self::field_name(&drilldown.field),
                ClickhouseDataType::Identifier,
                None,
            );
        }

        if with_totals {
            self.sql.push_str(" WITH TOTALS");
        }
    }

    /// Add the `WHERE` clause with the filters if any.
    fn add_filters_where(&mut self, filters: &[Filter], source_fields: &Fields) {
        if !filters.is_empty() {
            self.sql.push_str("\nWHERE ");
            self.add_filters(filters, source_fields, FilterSeparator::And);
        }
    }

    /// Add the list of filters.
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

    /// Add a filter and its params to the query.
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
                    self.add_param(
                        &Self::field_name(field),
                        field.clone(),
                        ClickhouseDataType::Identifier,
                        None,
                    );

                    // comparing to NULL is done using `IS [NOT] NULL`, not `=`
                    if value.is_null() {
                        self.sql.push_str(" IS");

                        if filter.negate {
                            self.sql.push_str(" NOT");
                        }

                        self.sql.push_str(" NULL")
                    } else {
                        if filter.negate {
                            self.sql.push('!');
                        }

                        self.sql.push('=');

                        let value_name = &self.filter_value_name(filter);

                        self.add_param(
                            value_name,
                            Self::value_string(value),
                            ClickhouseDataType::from(value),
                            source_fields.get(field.as_str()).copied(),
                        );
                    }
                }
            }

            FilterKind::In(values) => {
                if let Some(field) = filter.field.as_ref() {
                    self.add_param(
                        &Self::field_name(field),
                        field.clone(),
                        ClickhouseDataType::Identifier,
                        None,
                    );

                    if filter.negate {
                        self.sql.push_str(" NOT");
                    }

                    self.sql.push_str(" IN[");

                    let target_data_type = source_fields.get(field.as_str()).copied();

                    let mut values = values.iter();

                    if let Some(value) = values.next() {
                        let value_name = &self.filter_value_name(filter);

                        self.add_param(
                            value_name,
                            Self::value_string(value),
                            ClickhouseDataType::from(value),
                            target_data_type,
                        );
                    }

                    for value in values {
                        self.sql.push(',');

                        let value_name = &self.filter_value_name(filter);

                        self.add_param(
                            value_name,
                            Self::value_string(value),
                            ClickhouseDataType::from(value),
                            target_data_type,
                        )
                    }

                    self.sql.push(']');
                }
            }

            FilterKind::Lt(value) => {
                self.add_comparison_filter(filter, value, source_fields, "<");
            }

            FilterKind::Lte(value) => {
                self.add_comparison_filter(filter, value, source_fields, "<=");
            }

            FilterKind::Gt(value) => {
                self.add_comparison_filter(filter, value, source_fields, ">");
            }

            FilterKind::Gte(value) => {
                self.add_comparison_filter(filter, value, source_fields, ">=");
            }

            FilterKind::Range([low_value, high_value]) => {
                if let Some(field) = &filter.field {
                    if filter.negate {
                        self.sql.push_str("NOT");
                    }

                    self.sql.push('(');

                    let field_name = &Self::field_name(field);

                    self.add_param(
                        field_name,
                        field.clone(),
                        ClickhouseDataType::Identifier,
                        None,
                    );

                    self.sql.push_str(">=");

                    let target_data_type = source_fields.get(field.as_str()).copied();

                    let low_value_name = &self.filter_value_name(filter);

                    self.add_param(
                        low_value_name,
                        Self::value_string(low_value),
                        ClickhouseDataType::from(low_value),
                        target_data_type,
                    );

                    self.sql.push_str(" AND ");

                    // field has been added to param map already
                    self.add_sql_param(field_name, ClickhouseDataType::Identifier, None);

                    self.sql.push_str("<=");

                    let high_value_name = &self.filter_value_name(filter);

                    self.add_param(
                        high_value_name,
                        Self::value_string(high_value),
                        ClickhouseDataType::from(high_value),
                        target_data_type,
                    );

                    self.sql.push(')');
                }
            }
        }
    }

    /// Add a comparison filter to the query. (>, >=, <, <=)
    fn add_comparison_filter(
        &mut self,
        filter: &Filter,
        value: &FilterValue,
        source_fields: &Fields,
        comparator: &str,
    ) {
        if let Some(field) = filter.field.as_ref() {
            if filter.negate {
                self.sql.push_str("NOT ")
            }

            self.add_param(
                &Self::field_name(field),
                field.clone(),
                ClickhouseDataType::Identifier,
                None,
            );

            self.sql.push_str(comparator);

            let value_name = &self.filter_value_name(filter);

            self.add_param(
                value_name,
                Self::value_string(value),
                ClickhouseDataType::from(value),
                source_fields.get(field.as_str()).copied(),
            );
        }
    }

    /// Add a combinator filter to the query. (AND/OR)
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

    /// Add `ORDER BY` clause if query has sort fields.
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
            self.sql.push(',');

            self.add_sort(item);
        }
    }

    fn add_sort(&mut self, sort: &Sort) {
        self.add_param(
            &Self::sort_field_name(sort),
            sort.field.clone(),
            ClickhouseDataType::Identifier,
            None,
        );

        match sort.direction {
            Direction::Asc => self.sql.push_str(" ASC"),
            Direction::Desc => self.sql.push_str(" DESC"),
        }

        self.sql.push_str(" NULLS ");

        match sort.nulls {
            Nulls::First => self.sql.push_str("FIRST"),
            Nulls::Last => self.sql.push_str("LAST"),
        }
    }

    /// Add `LIMIT` clause if limit given.
    fn add_limit(&mut self, limit: Option<u32>) {
        if let Some(limit) = limit {
            self.sql.push_str("\nLIMIT ");

            self.add_param(
                "limit_value",
                limit.to_string(),
                ClickhouseDataType::UInt32,
                None,
            );
        }
    }

    /// Add `FROM` clause to the query.
    fn add_from(&mut self, source_name: String) {
        let param_name = format!("source_{}", source_name);

        self.sql.push_str("\nFROM ");

        self.add_param(
            &param_name,
            source_name,
            ClickhouseDataType::Identifier,
            None,
        );
    }

    /// Add the param to the sql query and the params map.
    fn add_param(
        &mut self,
        name: &str,
        value: String,
        data_type: ClickhouseDataType,
        target_data_type: Option<DataType>,
    ) {
        // FIXME: HANDLE SPACES IN PARAM NAMES
        self.add_sql_param(name, data_type, target_data_type);

        self.params.insert(format!("param_{}", name), value);
    }

    /// Add a param only to the sql query.
    /// Target data type is relevant for value types that need special parsing,
    /// like timestamp strings.
    fn add_sql_param(
        &mut self,
        name: &str,
        data_type: ClickhouseDataType,
        target_data_type: Option<DataType>,
    ) {
        // add datetime parse fn if needed
        if target_data_type == Some(DataType::Timestamp) {
            self.sql.push_str(PARSE_DATE_TIME_FN);
        }

        // add {param_name:param_data_type} to the sql string
        self.sql.push('{');
        self.sql.push_str(name);
        self.sql.push(':');
        self.sql.push_str(data_type.as_str());
        self.sql.push('}');

        // close datetime parse fn parentheses
        if target_data_type == Some(DataType::Timestamp) {
            self.sql.push(')');
        }
    }

    fn subquery_name(&mut self) -> String {
        format!("subquery_{}", self.get_subquery_id())
    }

    /// Get and increment the subquery counter value.
    fn get_subquery_id(&mut self) -> u32 {
        let id = self.subquery_counter;

        self.subquery_counter += 1;

        id
    }

    /// Create a (query level) unique name for a filter value.
    fn filter_value_name(&mut self, filter: &Filter) -> String {
        format!(
            "filter_{}_{}_value",
            self.get_filter_id(),
            filter.default_name()
        )
    }

    /// Get and increment the filter counter value.
    fn get_filter_id(&mut self) -> u32 {
        let id = self.filter_counter;

        self.filter_counter += 1;

        id
    }

    /// If a JSON Value is a string `to_string` will return it inside double
    /// quotes.
    /// e.g.: Value::String("hello").to_string() will return "\"hello\"".
    /// We don't want the string to be quoted, so we need to handle string
    /// Values differently.
    ///
    /// Clickhouse doesn't have actual booleans, it uses 0 and 1 instead.
    fn value_string(value: &FilterValue) -> String {
        match value {
            FilterValue::Boolean(b) => if *b { "1" } else { "0" }.to_string(),
            _ => value.to_string(),
        }
    }

    fn field_name(field: &str) -> String {
        format!("field_{}", field)
    }

    fn sort_field_name(sort: &Sort) -> String {
        format!("{}_field", sort.default_name())
    }
}

enum ClickhouseDataType {
    Identifier,
    Bool,
    Double,
    Text,
    /// Used for LIMIT.
    UInt32,
}

impl ClickhouseDataType {
    const IDENTIFIER: &'static str = "Identifier";
    const BOOL: &'static str = "Bool";
    const DOUBLE: &'static str = "Double";
    const TEXT: &'static str = "Text";
    const UINT32: &'static str = "UInt32";

    fn as_str(&self) -> &str {
        use ClickhouseDataType::*;

        match self {
            Identifier => Self::IDENTIFIER,
            Bool => Self::BOOL,
            Double => Self::DOUBLE,
            Text => Self::TEXT,
            UInt32 => Self::UINT32,
        }
    }
}

impl From<&FilterValue> for ClickhouseDataType {
    /// Translate JSON type to Clickhouse data type.
    fn from(value: &FilterValue) -> ClickhouseDataType {
        match value {
            FilterValue::Boolean(_) => ClickhouseDataType::Bool,
            FilterValue::Number(_) => ClickhouseDataType::Double,
            FilterValue::Text(_) => ClickhouseDataType::Text,
            // validation should make sure that no other Value variants go
            // through
            _ => ClickhouseDataType::Text,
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
mod test {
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
                    "SELECT sum({field_test:Identifier}) AS \"metric_sum_test\"\n",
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
                    "SELECT avg({field_testing:Identifier}) AS \"metric_avg_testing\"\n",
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
                    " AS \"metric_count_distinct_cd1_cd2\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "\"metric_quantile_test_quantile\"\n",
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
                    " AS \"metric_sum_sum1_sum2\",",
                    "avg({field_avg:Identifier}) AS \"metric_avg_avg\",",
                    "count(distinct {field_cd1:Identifier},",
                    "{field_cd2:Identifier}) AS \"metric_count_distinct_cd1_cd2\",",
                    "count() AS \"metric_count\",",
                    "quantile(0.1234)({field_quantile:Identifier}) AS ",
                    "\"metric_quantile_quantile\"\n",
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
                    "{field_field_3:Identifier} IS NULL) AS \"metric_sum_field_1_field_2\"\n",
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
                    " AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    ",count() AS \"metric_count\"\n",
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
                    ",count() AS \"metric_count\"\n",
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
                    "avg({field_test_field:Identifier}) AS \"metric_avg_test_field\"\n",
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
                    "avg({field_test_field:Identifier}) AS \"metric_avg_test_field\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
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
                        field: "metric_count".to_string(),
                        direction: Direction::Asc,
                        nulls: Nulls::Last,
                    }],
                ),
                schema_1(),
                concat!(
                    "SELECT count() AS \"metric_count\"\n",
                    "FROM {source_table_1:Identifier}\n",
                    "ORDER BY {sort_metric_count_asc_nulls_last_field:Identifier} ",
                    "ASC NULLS LAST\n",
                    "FORMAT JSON"
                ),
                HashMap::<String, String>::from_iter(
                    vec![
                        ("param_source_table_1".to_string(), table_name.to_string()),
                        (
                            "param_sort_metric_count_asc_nulls_last_field".to_string(),
                            "metric_count".to_string(),
                        ),
                    ]
                    .into_iter(),
                ),
            ),
            (
                Query::with_sort(
                    vec![MetricOp::row_count()],
                    vec![Sort {
                        field: "metric_count".to_string(),
                        direction: Direction::Desc,
                        nulls: Nulls::Last,
                    }],
                ),
                schema_1(),
                concat!(
                    "SELECT count() AS \"metric_count\"\n",
                    "FROM {source_table_1:Identifier}\n",
                    "ORDER BY {sort_metric_count_desc_nulls_last_field:Identifier} ",
                    "DESC NULLS LAST\n",
                    "FORMAT JSON"
                ),
                HashMap::<String, String>::from_iter(
                    vec![
                        ("param_source_table_1".to_string(), table_name.to_string()),
                        (
                            "param_sort_metric_count_desc_nulls_last_field".to_string(),
                            "metric_count".to_string(),
                        ),
                    ]
                    .into_iter(),
                ),
            ),
            (
                Query::with_sort(
                    vec![MetricOp::row_count()],
                    vec![Sort {
                        field: "metric_count".to_string(),
                        direction: Direction::Asc,
                        nulls: Nulls::First,
                    }],
                ),
                schema_1(),
                concat!(
                    "SELECT count() AS \"metric_count\"\n",
                    "FROM {source_table_1:Identifier}\n",
                    "ORDER BY {sort_metric_count_asc_nulls_first_field:Identifier} ",
                    "ASC NULLS FIRST\n",
                    "FORMAT JSON"
                ),
                HashMap::<String, String>::from_iter(
                    vec![
                        ("param_source_table_1".to_string(), table_name.to_string()),
                        (
                            "param_sort_metric_count_asc_nulls_first_field".to_string(),
                            "metric_count".to_string(),
                        ),
                    ]
                    .into_iter(),
                ),
            ),
            (
                Query::with_sort(
                    vec![MetricOp::row_count()],
                    vec![Sort {
                        field: "metric_count".to_string(),
                        direction: Direction::Desc,
                        nulls: Nulls::First,
                    }],
                ),
                schema_1(),
                concat!(
                    "SELECT count() AS \"metric_count\"\n",
                    "FROM {source_table_1:Identifier}\n",
                    "ORDER BY ",
                    "{sort_metric_count_desc_nulls_first_field:Identifier} DESC NULLS FIRST\n",
                    "FORMAT JSON"
                ),
                HashMap::<String, String>::from_iter(
                    vec![
                        ("param_source_table_1".to_string(), table_name.to_string()),
                        (
                            "param_sort_metric_count_desc_nulls_first_field".to_string(),
                            "metric_count".to_string(),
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
                            field: "metric_count".to_string(),
                            direction: Direction::Desc,
                            nulls: Nulls::First,
                        },
                        Sort {
                            field: "metric_avg_avg".to_string(),
                            direction: Direction::Asc,
                            nulls: Nulls::Last,
                        },
                    ],
                ),
                Schema::with_fields(&[("avg", DataType::Number)]),
                concat!(
                    "SELECT count() AS \"metric_count\",",
                    "avg({field_avg:Identifier}) AS \"metric_avg_avg\"\n",
                    "FROM {source_table_1:Identifier}\n",
                    "ORDER BY ",
                    "{sort_metric_count_desc_nulls_first_field:Identifier} DESC NULLS FIRST,",
                    "{sort_metric_avg_avg_asc_nulls_last_field:Identifier} ASC NULLS LAST\n",
                    "FORMAT JSON"
                ),
                HashMap::<String, String>::from_iter(
                    vec![
                        ("param_source_table_1".to_string(), table_name.to_string()),
                        (
                            "param_sort_metric_count_desc_nulls_first_field".to_string(),
                            "metric_count".to_string(),
                        ),
                        ("param_field_avg".to_string(), "avg".to_string()),
                        (
                            "param_sort_metric_avg_avg_asc_nulls_last_field".to_string(),
                            "metric_avg_avg".to_string(),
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
                            field: "metric_count".to_string(),
                            direction: Direction::Desc,
                            nulls: Nulls::First,
                        },
                        Sort {
                            field: "metric_sum_sum".to_string(),
                            direction: Direction::Asc,
                            nulls: Nulls::First,
                        },
                        Sort {
                            field: "metric_avg_avg".to_string(),
                            direction: Direction::Desc,
                            nulls: Nulls::Last,
                        },
                        Sort {
                            field: "metric_count_distinct_cd1_cd2".to_string(),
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
                    "SELECT count() AS \"metric_count\",",
                    "sum({field_sum:Identifier}) AS \"metric_sum_sum\",",
                    "avg({field_avg:Identifier}) AS \"metric_avg_avg\",",
                    "count(distinct {field_cd1:Identifier},{field_cd2:Identifier})",
                    " AS \"metric_count_distinct_cd1_cd2\"\n",
                    "FROM {source_table_1:Identifier}\n",
                    "ORDER BY ",
                    "{sort_metric_count_desc_nulls_first_field:Identifier} DESC NULLS FIRST,",
                    "{sort_metric_sum_sum_asc_nulls_first_field:Identifier} ASC NULLS FIRST,",
                    "{sort_metric_avg_avg_desc_nulls_last_field:Identifier} DESC NULLS LAST,",
                    "{sort_metric_count_distinct_cd1_cd2_asc_nulls_last_field:Identifier} ",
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
                            "param_sort_metric_count_desc_nulls_first_field".to_string(),
                            "metric_count".to_string(),
                        ),
                        (
                            "param_sort_metric_sum_sum_asc_nulls_first_field".to_string(),
                            "metric_sum_sum".to_string(),
                        ),
                        (
                            "param_sort_metric_avg_avg_desc_nulls_last_field".to_string(),
                            "metric_avg_avg".to_string(),
                        ),
                        (
                            "param_sort_metric_count_distinct_cd1_cd2_asc_nulls_last_field"
                                .to_string(),
                            "metric_count_distinct_cd1_cd2".to_string(),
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
            "SELECT count() AS \"metric_count\"\n",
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

        let ch_query =
            ClickhouseQuery::build(&validate_extend(query, &schema).unwrap(), table_name);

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
                    "SELECT count() AS \"metric_count\"\n",
                    "FROM {source_table_1:Identifier}\n",
                    ")\n",
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
                    "FROM {source_table_1:Identifier}\n",
                    "),\n",
                    "subquery_1 AS (\n",
                    "SELECT count() AS \"metric_count\"\n",
                    "FROM {source_subquery_0:Identifier}\n",
                    ")\n",
                    "SELECT count() AS \"metric_count\"\n",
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
                    "SELECT count() AS \"metric_count\"\n",
                    "FROM {source_table_1:Identifier}\n",
                    "),\n",
                    "subquery_1 AS (\n",
                    "SELECT count() AS \"metric_count\"\n",
                    "FROM {source_subquery_0:Identifier}\n",
                    "),\n",
                    "subquery_2 AS (\n",
                    "SELECT count() AS \"metric_count\"\n",
                    "FROM {source_subquery_1:Identifier}\n",
                    ")\n",
                    "SELECT count() AS \"metric_count\"\n",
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
                        "metric_sum_sum_field",
                        "custom_drilldown_name",
                        "custom_avg_name",
                        "metric_count",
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
                    "sum({field_sum_field:Identifier}) AS \"metric_sum_sum_field\",",
                    "{field_field_2:Identifier} AS \"custom_drilldown_name\",",
                    "avg({field_avg_field:Identifier}) AS \"custom_avg_name\",",
                    "count() AS \"metric_count\",",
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
}
