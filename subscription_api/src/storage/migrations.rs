use crate::config::PostgresConfig;
use diesel::Connection;
use diesel_migrations::{embed_migrations, EmbeddedMigrations, MigrationHarness};
use tracing::debug;

pub const MIGRATIONS: EmbeddedMigrations = embed_migrations!("../migrations");

pub fn run_migrations(c: &PostgresConfig, password: Option<&str>) {
    let db_url = format!(
        "postgres://{}:{}@{}:{}/{}",
        c.user,
        password.unwrap_or(""),
        c.host,
        c.port.map(|p| p.to_string()).unwrap_or("".to_owned()),
        c.db
    );
    let mut conn = diesel::PgConnection::establish(&db_url).unwrap();
    let versions = conn.run_pending_migrations(MIGRATIONS).unwrap();
    if versions.len() > 0 {
        debug!("Run migrations {:?}", versions)
    }
}
