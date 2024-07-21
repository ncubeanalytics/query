use crate::config::PostgresConfig;
use diesel::Connection;
use diesel_migrations::{embed_migrations, EmbeddedMigrations, MigrationHarness};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use tracing::debug;

pub const MIGRATIONS: EmbeddedMigrations = embed_migrations!("../migrations");

pub fn run_migrations(c: &PostgresConfig, password: Option<&str>) {
    let db_url = format!(
        "postgres://{}:{}@{}:{}/{}",
        enc(&c.user),
        enc(&password.unwrap_or("")),
        enc(&c.host),
        enc(&c.port.map(|p| p.to_string()).unwrap_or("".to_owned())),
        enc(&c.db)
    );
    let mut conn = diesel::PgConnection::establish(&db_url).unwrap();
    let versions = conn.run_pending_migrations(MIGRATIONS).unwrap();
    if versions.len() > 0 {
        debug!("Run migrations {:?}", versions)
    }
}

fn enc(s: &str) -> String {
    utf8_percent_encode(s, NON_ALPHANUMERIC).to_string()
}
