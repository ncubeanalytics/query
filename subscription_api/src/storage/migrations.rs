use crate::config::PostgresConfig;
use diesel::Connection;
use diesel_migrations::{embed_migrations, EmbeddedMigrations, MigrationHarness};
use tracing::debug;

pub const MIGRATIONS: EmbeddedMigrations = embed_migrations!("../migrations");

pub fn run_migrations(c: &PostgresConfig) {
    let mut conn = diesel::PgConnection::establish(&c.uri).unwrap();
    let versions = conn.run_pending_migrations(MIGRATIONS).unwrap();
    if versions.len() > 0 {
        debug!("Run migrations {:?}", versions)
    }
}
