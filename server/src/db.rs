//! Storage.
//!
//! SQLite rather than a separate database server: this runs on a single NUC,
//! the working set is a few thousand small text rows, and one self-contained
//! file is far easier to back up than a container with a volume. WAL mode is
//! on so reads never block the writer.

use anyhow::Context;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::str::FromStr;

pub type Db = SqlitePool;

/// Opens the database, creating and migrating it if needed.
pub async fn connect(url: &str) -> anyhow::Result<Db> {
    let options = SqliteConnectOptions::from_str(url)
        .with_context(|| format!("invalid database url: {url}"))?
        .create_if_missing(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        // Without this a concurrent write returns "database is locked"
        // immediately rather than waiting for the lock to clear.
        .busy_timeout(std::time::Duration::from_secs(5));

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await
        .context("could not open the database")?;

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .context("could not apply migrations")?;

    Ok(pool)
}
