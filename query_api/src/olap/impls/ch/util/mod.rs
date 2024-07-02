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

            // XXX: implement
            FilterKind::StartsWith(_) | FilterKind::Contains(_) => unimplemented!(),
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
mod tests;
