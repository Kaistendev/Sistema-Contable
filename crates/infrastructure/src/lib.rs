use std::time::Duration;

use sqlx::{PgPool, postgres::PgPoolOptions};
use thiserror::Error;

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations/postgresql");

#[derive(Clone)]
pub struct PgStore {
    pool: PgPool,
}

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("Database connection failed")]
    Connection(#[from] sqlx::Error),
    #[error("Database migration failed")]
    Migration(#[from] sqlx::migrate::MigrateError),
}

impl PgStore {
    pub async fn connect(database_url: &str) -> Result<Self, StoreError> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .acquire_timeout(Duration::from_secs(5))
            .connect(database_url)
            .await?;

        Ok(Self { pool })
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub async fn migrate(&self) -> Result<(), StoreError> {
        MIGRATOR.run(&self.pool).await?;
        Ok(())
    }
}
