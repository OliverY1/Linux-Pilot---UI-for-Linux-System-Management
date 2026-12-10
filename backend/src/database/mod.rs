use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
pub async fn open(path: &Path) -> anyhow::Result<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(std::time::Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;
    sqlx::migrate::Migrator::new(EmbeddedMigrations)
        .await?
        .run(&pool)
        .await?;
    Ok(pool)
}
pub async fn audit(
    pool: &SqlitePool,
    actor: Option<&str>,
    action: &str,
    target: &str,
    outcome: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO audit(timestamp,actor,action,target,outcome) VALUES(?,?,?,?,?)")
        .bind(now())
        .bind(actor)
        .bind(action)
        .bind(target)
        .bind(outcome)
        .execute(pool)
        .await?;
    Ok(())
}

// Embedded through a tiny build script so SQLite-only builds do not need SQLx's
// procedural macro dependency tree (including unused database drivers).
include!(concat!(env!("OUT_DIR"), "/migrations.rs"));
#[derive(Debug)]
struct EmbeddedMigrations;
type MigrationFuture<'s> = std::pin::Pin<
    Box<
        dyn std::future::Future<
                Output = Result<Vec<sqlx::migrate::Migration>, sqlx::error::BoxDynError>,
            > + Send
            + 's,
    >,
>;
impl<'s> sqlx::migrate::MigrationSource<'s> for EmbeddedMigrations {
    fn resolve(self) -> MigrationFuture<'s> {
        Box::pin(async { Ok(embedded_migrations()) })
    }
}
