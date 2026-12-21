use std::{str::FromStr, time::Duration};

use sqlx::{
    AssertSqlSafe, Connection, PgConnection, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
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
    #[error("Database URL must include a valid database name and role")]
    InvalidDatabaseTarget,
}

impl PgStore {
    pub async fn create_database_if_missing(
        database_url: &str,
        admin_database_url: Option<&str>,
    ) -> Result<(), StoreError> {
        let target = PgConnectOptions::from_str(database_url)?;
        let database = target
            .get_database()
            .filter(|name| !name.trim().is_empty())
            .ok_or(StoreError::InvalidDatabaseTarget)?;
        let database_identifier = quote_identifier(database)?;
        let owner_identifier = quote_identifier(target.get_username())?;
        let admin = match admin_database_url {
            Some(url) => PgConnectOptions::from_str(url)?.database("postgres"),
            None => target.clone().database("postgres"),
        };
        let mut connection = PgConnection::connect_with(&admin).await?;

        sqlx::query("SELECT pg_advisory_lock($1)")
            .bind(7_954_312_061_i64)
            .execute(&mut connection)
            .await?;

        let result = async {
            let exists = sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1)",
            )
            .bind(database)
            .fetch_one(&mut connection)
            .await?;

            if !exists {
                sqlx::query(AssertSqlSafe(format!(
                    "CREATE DATABASE {database_identifier} OWNER {owner_identifier}"
                )))
                .execute(&mut connection)
                .await?;
            }
            Ok::<(), sqlx::Error>(())
        }
        .await;

        let unlock_result = sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(7_954_312_061_i64)
            .execute(&mut connection)
            .await;
        connection.close().await?;
        result?;
        unlock_result?;
        Ok(())
    }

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

fn quote_identifier(identifier: &str) -> Result<String, StoreError> {
    if identifier.trim().is_empty() || identifier.len() > 63 {
        return Err(StoreError::InvalidDatabaseTarget);
    }
    Ok(format!("\"{}\"", identifier.replace('"', "\"\"")))
}

#[cfg(test)]
mod tests {
    use super::{StoreError, quote_identifier};

    #[test]
    fn database_identifiers_are_quoted_and_escaped() {
        assert_eq!(
            quote_identifier("accounting_demo").unwrap(),
            "\"accounting_demo\""
        );
        assert_eq!(quote_identifier("db\"name").unwrap(), "\"db\"\"name\"");
    }

    #[test]
    fn invalid_or_overlong_database_identifiers_are_rejected() {
        assert!(matches!(
            quote_identifier("  "),
            Err(StoreError::InvalidDatabaseTarget)
        ));
        assert!(matches!(
            quote_identifier(&"a".repeat(64)),
            Err(StoreError::InvalidDatabaseTarget)
        ));
    }
}
