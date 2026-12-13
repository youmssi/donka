//! Shared persistence for Studio: the connection pool, the migrations and a
//! readiness probe. Business modules own their tables and queries; this crate
//! only owns what every module needs to reach PostgreSQL.

use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;
use std::time::Duration;

pub use sqlx::PgPool;

/// The oldest PostgreSQL major version Studio runs on (DNK-104). Newer majors are accepted: CI
/// runs the suites on the newest one before an installation is moved to it.
pub const MIN_POSTGRES_MAJOR: u32 = 18;

/// Every migration of Studio, embedded at build time from `/migrations`.
pub static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

#[derive(Debug, Clone)]
pub struct DbOptions {
    pub max_connections: u32,
    /// How long a request waits for a free connection before failing.
    pub acquire_timeout: Duration,
}

impl Default for DbOptions {
    fn default() -> Self {
        Self {
            max_connections: 10,
            acquire_timeout: Duration::from_secs(5),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("cannot connect to PostgreSQL: {0}")]
    Connect(#[source] sqlx::Error),
    #[error("database migration failed: {0}")]
    Migrate(#[source] sqlx::migrate::MigrateError),
    #[error("cannot read PostgreSQL's version: {0}")]
    Version(#[source] sqlx::Error),
    #[error(
        "PostgreSQL {found} is not supported: Studio needs PostgreSQL {MIN_POSTGRES_MAJOR} or later"
    )]
    Unsupported { found: u32 },
}

/// Connects eagerly so a wrong `DATABASE_URL` fails at startup, not on the first request.
pub async fn connect(url: &str, options: &DbOptions) -> Result<PgPool, DbError> {
    pool_options(options)
        .connect(url)
        .await
        .map_err(DbError::Connect)
}

/// A pool that connects on first use. For tests and tools that may never touch the database.
pub fn connect_lazy(url: &str, options: &DbOptions) -> Result<PgPool, DbError> {
    pool_options(options)
        .connect_lazy(url)
        .map_err(DbError::Connect)
}

/// Applies pending migrations. Safe to run on every start: applied ones are skipped.
pub async fn migrate(pool: &PgPool) -> Result<(), DbError> {
    MIGRATOR.run(pool).await.map_err(DbError::Migrate)
}

/// How many of Studio's migrations the database has not applied yet.
pub async fn pending_migrations(pool: &PgPool) -> Result<usize, sqlx::Error> {
    let exists: bool = sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations') IS NOT NULL")
        .fetch_one(pool)
        .await?;
    let applied: Vec<i64> = if exists {
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success")
            .fetch_all(pool)
            .await?
    } else {
        Vec::new()
    };
    Ok(MIGRATOR
        .iter()
        .filter(|migration| !applied.contains(&migration.version))
        .count())
}

/// The major version of the PostgreSQL server, for example 18.
pub async fn server_major(pool: &PgPool) -> Result<u32, sqlx::Error> {
    let number: String = sqlx::query_scalar("SHOW server_version_num")
        .fetch_one(pool)
        .await?;
    number
        .trim()
        .parse::<u32>()
        .map(major_of)
        .map_err(|err| sqlx::Error::Decode(Box::new(err)))
}

/// The server's major version when Studio supports it.
pub async fn supported_major(pool: &PgPool) -> Result<u32, DbError> {
    let found = server_major(pool).await.map_err(DbError::Version)?;
    if found < MIN_POSTGRES_MAJOR {
        return Err(DbError::Unsupported { found });
    }
    Ok(found)
}

/// `server_version_num` is the major times 10 000 plus the minor (180001 is 18.1).
fn major_of(version_num: u32) -> u32 {
    version_num / 10_000
}

/// True when the database answers within `timeout`.
pub async fn is_ready(pool: &PgPool, timeout: Duration) -> bool {
    matches!(
        tokio::time::timeout(timeout, sqlx::query("SELECT 1").execute(pool)).await,
        Ok(Ok(_))
    )
}

fn pool_options(options: &DbOptions) -> PgPoolOptions {
    PgPoolOptions::new()
        .max_connections(options.max_connections)
        .acquire_timeout(options.acquire_timeout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_major_is_read_from_the_version_number() {
        assert_eq!(major_of(180_001), 18);
        assert_eq!(major_of(190_000), 19);
        assert_eq!(major_of(160_010), 16);
    }

    #[test]
    fn an_old_major_is_named_in_the_refusal() {
        let message = DbError::Unsupported { found: 16 }.to_string();
        assert_eq!(
            message,
            "PostgreSQL 16 is not supported: Studio needs PostgreSQL 18 or later"
        );
    }
}
