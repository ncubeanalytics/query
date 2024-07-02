use deadpool_postgres::{
    Config as DeadpoolConfig, ManagerConfig, Pool, PoolConfig, RecyclingMethod, Runtime,
};
use tokio_postgres::{types::Json, NoTls};

use lib::subscription::Subscription;

use crate::config::PostgresConfig;

pub mod error;
pub mod migrations;

use error::{Result, StorageError};

const POOL_MAX_SIZE: usize = 50;

pub struct Storage {
    pool: Pool,
}

impl Storage {
    pub fn new(config: &PostgresConfig, run_migrations: bool) -> Result<Storage> {
        let pool_config = Storage::new_dp_config(config);
        if run_migrations {
            migrations::run_migrations(&config, pool_config.password.as_deref())
        }
        // does this pre-connect to postgres? asnwer: NO
        let pool = pool_config.create_pool(Some(Runtime::Tokio1), NoTls)?;

        Ok(Storage { pool })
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

    /// Returns the list of tenant subscriptions as JSON.
    pub async fn list(
        &self,
        tenant_id: i32,
        schema_key: Option<&str>,
        delivery_type: Option<&str>,
        query: Option<&str>,
    ) -> Result<Vec<u8>> {
        let db = self.pool.get().await?;

        // language=SQL
        let sql = r#"
with subscriptions as (
    select subscription_id, created, schema_key, query, delivery_parameters as delivery
    from subscription
    where tenant_id = $1
    and active
    and ($2::text is NULL OR schema_key = $2)
    and ($3::text is NULL OR delivery_type = $3)
    and ($4::text is NULL OR query @> $4::text::jsonb)
)
select convert_to(json_build_object(
    'count', count(*),
    'items', coalesce(json_agg(s order by created desc), '[]'::json)
)::text, 'utf8') as subscriptions
from subscriptions as s;
"#;

        let res = db
            .query_one(sql, &[&tenant_id, &schema_key, &delivery_type, &query])
            .await?;

        Ok(res.try_get("subscriptions")?)
    }

    /// Returns the added subscription as JSON.
    pub async fn add(&self, tenant_id: i32, subscription: &Subscription) -> Result<Vec<u8>> {
        let db = self.pool.get().await?;

        let res = db
            .query_one(
                // language=SQL
                r#"
					with subscription as (
						insert into subscription(tenant_id, schema_key, query, delivery_type, delivery_parameters)
						values ($1, $2, $3, $4, $5)
						returning subscription_id, created, schema_key, query, delivery_parameters as delivery
					)
					select convert_to(json_build_object('item', row_to_json(s))::text, 'utf8') as subscription
					from subscription as s;
				"#,
                &[
                    &tenant_id,
                    &subscription.schema_key,
                    &Json(&subscription.query),
                    &subscription.delivery.type_str(),
                    &Json(&subscription.delivery),
                ],
            )
            .await?;

        Ok(res.try_get("subscription")?)
    }

    /// Returns the removed subscription as JSON.
    /// Subscription will only be removed if it's tenant id matches `tenant_id`.
    pub async fn remove(&self, tenant_id: i32, subscription_id: i32) -> Result<Vec<u8>> {
        let db = self.pool.get().await?;

        let res = db
            .query_opt(
                // language=SQL
                r#"
                    with subscription as (
                        update subscription set active=false, removed=now(),
                            subscriptions_change=nextval('subscriptions_change_sequence')
                        where tenant_id=$1 and subscription_id=$2 and active
                        returning subscription_id, created, schema_key, query, delivery_parameters as delivery
                    )
                    select convert_to(json_build_object('item', row_to_json(s))::text, 'utf8') as subscription
                    from subscription as s;
                "#,
                &[&tenant_id, &subscription_id],
            )
            .await?;

        Ok(res
            // no row means subscription wasn't found or tenant id doesn't match
            .ok_or_else(|| StorageError::subscription_not_found(subscription_id))?
            .try_get("subscription")?)
    }
}

impl From<&PostgresConfig> for DeadpoolConfig {
    fn from(config: &PostgresConfig) -> DeadpoolConfig {
        let mut dp_config = DeadpoolConfig::new();
        dp_config.user = Some(config.user.clone());
        if let Some(password_path) = &config.password_path {
            let password = std::fs::read_to_string(password_path)
                .expect(&format!("Failed to read file '{}'", password_path));
            dp_config.password = Some(password);
        }
        dp_config.host = Some(config.host.clone());
        dp_config.port = config.port;
        dp_config.dbname = Some(config.db.clone());
        dp_config.application_name = config.application_name.clone();

        dp_config
    }
}
