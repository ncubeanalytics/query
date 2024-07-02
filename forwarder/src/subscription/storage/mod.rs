use deadpool_postgres::{
    Config as DeadpoolConfig, ManagerConfig, Pool, PoolConfig, RecyclingMethod, Runtime,
};
use tokio_postgres::types::ToSql;
use tokio_postgres::{types::Json, NoTls, Row};

use lib::query::Query;
use lib::subscription::{Delivery, Subscription as LibSubscription};

use crate::config::PostgresConfig;

pub mod error;

use error::{Result, SubscriptionStorageError};

use super::{Subscription, SubscriptionChange, SubscriptionProgress};

const POOL_MAX_SIZE: usize = 50;

pub struct SubscriptionStorage {
    pool: Pool,
    latest_subscription_change: i64,
}

impl SubscriptionStorage {
    pub fn new(config: &PostgresConfig) -> Result<SubscriptionStorage> {
        let pool_config = SubscriptionStorage::new_dp_config(config);

        let pool = pool_config.create_pool(Some(Runtime::Tokio1), NoTls)?;

        Ok(SubscriptionStorage {
            pool,
            latest_subscription_change: 0,
        })
    }

    fn new_dp_config(pg_config: &PostgresConfig) -> DeadpoolConfig {
        let mut dp_config = DeadpoolConfig::from(pg_config);

        dp_config.manager = Some(ManagerConfig {
            recycling_method: RecyclingMethod::Fast,
        });

        dp_config.pool = Some(PoolConfig {
            max_size: POOL_MAX_SIZE,
            ..PoolConfig::default()
        });

        dp_config
    }

    /// Get all subscriptions changed after the current latest_subscription_change.
    pub(super) async fn get_latest_changes(&mut self) -> Result<Vec<SubscriptionChange>> {
        let db = self.pool.get().await?;

        let stmt = db
            .prepare_cached(
                r#"
                select subscription_id, schema_id, query, delivery_parameters as delivery, active,
                    subscriptions_change
                from subscription
                where subscriptions_change>$1;
                "#,
            )
            .await?;

        let rows = db.query(&stmt, &[&self.latest_subscription_change]).await?;

        let mut changes = Vec::with_capacity(rows.len());

        for row in rows {
            let subscriptions_change = row.try_get("subscriptions_change")?;
            if subscriptions_change > self.latest_subscription_change {
                self.latest_subscription_change = subscriptions_change;
            }

            changes.push(row_to_change(row)?);
        }

        Ok(changes)
    }

    /// Set the given list of subscriptions progress.
    pub(super) async fn set_progress(&self, subscriptions: &[SubscriptionProgress]) -> Result<()> {
        let (query, params) = Self::build_set_progress_query(subscriptions);

        let db = self.pool.get().await?;

        let stmt = db.prepare_cached(&query).await?;

        db.execute(&stmt, &params).await?;

        Ok(())
    }

    /// Returns the query string and the param list.
    fn build_set_progress_query(
        subscriptions: &[SubscriptionProgress],
    ) -> (String, Vec<&(dyn ToSql + Sync)>) {
        // build the query...
        let mut query =
            // 300 for the rest of the query
            String::with_capacity(Self::progress_query_values_cap(subscriptions.len()) + 300);

        query.push_str("with data as(values ");

        // create a value for each progress record

        let mut param_no = ParamNumbers::new();
        // each record has 3 params
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(3 * subscriptions.len());

        let mut subscriptions = subscriptions.iter();

        // add the first record without a leading comma
        if let Some(progress) = subscriptions.next() {
            Self::push_progress_value_to_query(progress, &mut query, &mut param_no, &mut params);
        }

        // add last record without trailing comma
        for progress in subscriptions {
            query.push(',');

            Self::push_progress_value_to_query(progress, &mut query, &mut param_no, &mut params);
        }

        query.push_str(
            r#") insert into subscriptions_progress(subscription_id,partition,"offset")
            select * from data
            on conflict on constraint subscription_progress_pk do
            update set "offset" = EXCLUDED."offset";
            "#,
        );

        (query, params)
    }

    /// Returns the next param_no to be used.
    fn push_progress_value_to_query<'p>(
        progress: &'p SubscriptionProgress,
        query: &mut String,
        param_no: &mut ParamNumbers,
        params: &mut Vec<&'p (dyn ToSql + Sync)>,
    ) {
        // subscription_id param
        query.push_str("($");
        query.push_str(&param_no.next().to_string());

        params.push(&progress.subscription_id);

        // partition param
        query.push_str(",$");
        query.push_str(&param_no.next().to_string());

        params.push(&progress.partition);

        // offset param
        query.push_str(",$");
        query.push_str(&param_no.next().to_string());

        params.push(&progress.offset);

        // close the value paranthesis
        query.push(')');
    }

    /// Calculate the string capacity needed to create the list of values for a set_progress query.
    /// If less than 3 records -> "($1,$2,$3)," -> 11 chars per record
    /// If more than 3 records -> 11 chars for first 3 records, then
    ///                        -> "($10,$11,$12)," -> 14 chars per record
    /// If more than 33 records -> 11 chars for first 3, 14 for next 30, then
    ///                         -> "($100,$101,$102)," -> 17 chars per record
    ///
    /// TODO: handle 4 digit params if they become common.
    fn progress_query_values_cap(subscriptions_len: usize) -> usize {
        if subscriptions_len <= 3 {
            11 * subscriptions_len
        } else if subscriptions_len <= 33 {
            // 11 * 3 = 33 for the first 3 records
            // 14 chars for each record after first 3
            33 + 14 * (subscriptions_len - 3)
        } else {
            // 11 * 3 + 30 * 14 = 33 + 420 = 453 for first 33 records
            // 17 chars for each record after first 33
            453 + 17 * (subscriptions_len - 33)
        }
    }
}

/// Turn a DB row into a subscription change.
/// If the subscription row is `active` it means it has been added.
/// If inactive it means that it has been deleted.
fn row_to_change(row: Row) -> Result<SubscriptionChange> {
    let Json(query): Json<Query> = row.try_get("query")?;
    let Json(delivery): Json<Delivery> = row.try_get("delivery")?;

    let subscription = Subscription {
        subscription_id: row.try_get("subscription_id")?,
        lib_subscription: LibSubscription {
            schema_id: row.try_get("schema_id")?,
            query,
            delivery,
        },
    };

    let active = row.try_get("active")?;
    if active {
        Ok(SubscriptionChange::Added(subscription))
    } else {
        Ok(SubscriptionChange::Removed(subscription))
    }
}

impl From<&PostgresConfig> for DeadpoolConfig {
    fn from(config: &PostgresConfig) -> DeadpoolConfig {
        let mut dp_config = DeadpoolConfig::new();
        dp_config.user = Some(config.user.clone());
        dp_config.password = config.password.clone();
        dp_config.host = Some(config.host.clone());
        dp_config.port = config.port;
        dp_config.dbname = Some(config.db.clone());

        dp_config
    }
}

/// Little struct to return the next param number for a query.
struct ParamNumbers {
    i: usize,
}

impl ParamNumbers {
    fn new() -> ParamNumbers {
        ParamNumbers { i: 1 }
    }

    fn next(&mut self) -> usize {
        let next = self.i;

        self.i += 1;

        next
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_build_set_progress_query() {
        let cases = [
            (
                vec![],
                r#"with data as(values )
                insert into subscriptions_progress(subscription_id,partition,"offset")
                select * from data
                on conflict on constraint subscription_progress_pk do
                update set "offset" = EXCLUDED."offset";
                "#,
                Vec::<&(dyn ToSql + Sync)>::new(),
            ),
            (
                vec![SubscriptionProgress::new(1, 1, 1)],
                r#"with data as(values ($1,$2,$3))
                insert into subscriptions_progress(subscription_id,partition,"offset")
                select * from data
                on conflict on constraint subscription_progress_pk do
                update set "offset" = EXCLUDED."offset";
                "#,
                vec![&1_i32, &1_i32, &1_i64],
            ),
            (
                vec![
                    SubscriptionProgress::new(1, 1, 1),
                    SubscriptionProgress::new(2, 2, 2),
                    SubscriptionProgress::new(3, 3, 3),
                    SubscriptionProgress::new(4, 4, 4),
                ],
                r#"with data as(values ($1,$2,$3),($4,$5,$6),($7,$8,$9),($10,$11,$12))
                insert into subscriptions_progress(subscription_id,partition,"offset")
                select * from data
                on conflict on constraint subscription_progress_pk do
                update set "offset" = EXCLUDED."offset";
                "#,
                vec![
                    &1_i32, &1_i32, &1_i64, &2_i32, &2_i32, &2_i64, &3_i32, &3_i32, &3_i64, &4_i32,
                    &4_i32, &4_i64,
                ],
            ),
        ];

        for (subscriptions, query, params) in cases {
            let (built_query, built_params) =
                SubscriptionStorage::build_set_progress_query(&subscriptions);

            assert_eq!(
                normalize_whitespace(query),
                normalize_whitespace(&built_query)
            );
            assert_eq!(params.len(), built_params.len());

            // TODO: find a way to compare the param values
            // can't compare &(dyn ToSql + Sync) because it doesn't impl PartialEq
            // can't use Any::downcast either
        }
    }

    impl SubscriptionProgress {
        fn new(subscription_id: i32, partition: i32, offset: i64) -> SubscriptionProgress {
            SubscriptionProgress {
                subscription_id,
                partition,
                offset,
            }
        }
    }

    /// Replace whitespace with a single space.
    fn normalize_whitespace(s: &str) -> String {
        s.split_whitespace()
            .map(String::from)
            .collect::<Vec<String>>()
            .join(" ")
    }
}
