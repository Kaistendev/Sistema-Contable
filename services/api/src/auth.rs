use std::sync::OnceLock;

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use thiserror::Error;
use uuid::Uuid;

const MIN_PASSWORD_LENGTH: usize = 12;
const MAX_PASSWORD_LENGTH: usize = 1024;

pub fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
}

pub fn verify_password(
    password: &str,
    encoded_hash: &str,
) -> Result<bool, argon2::password_hash::Error> {
    let hash = PasswordHash::new(encoded_hash)?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &hash)
        .is_ok())
}

pub fn validate_password(password: &str) -> bool {
    (MIN_PASSWORD_LENGTH..=MAX_PASSWORD_LENGTH).contains(&password.chars().count())
}

pub fn new_session_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub fn token_digest(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

#[derive(Clone, Debug)]
pub struct AuthPrincipal {
    pub user_id: Uuid,
    pub organization_id: Uuid,
    pub must_change_password: bool,
    pub token_hash: Vec<u8>,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct SessionResponse {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_at: DateTime<Utc>,
    pub user_id: Uuid,
    pub display_name: String,
    pub must_change_password: bool,
}

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("Invalid credentials")]
    Unauthorized,
    #[error("Login rate limit reached")]
    RateLimited,
    #[error("Password does not meet the password policy")]
    WeakPassword,
    #[error("Database operation failed")]
    Database(#[from] sqlx::Error),
}

#[derive(FromRow)]
struct LoginUser {
    id: Uuid,
    display_name: String,
    password_hash: String,
    status: String,
    must_change_password: bool,
    organization_id: Uuid,
}

#[derive(FromRow)]
struct PrincipalRow {
    user_id: Uuid,
    organization_id: Uuid,
    must_change_password: bool,
}

pub async fn create_session(
    pool: &PgPool,
    request: LoginRequest,
    ttl_seconds: i64,
) -> Result<SessionResponse, AuthError> {
    let email = request.email.trim().to_ascii_lowercase();
    if email.is_empty() || email.len() > 254 {
        return Err(AuthError::Unauthorized);
    }

    let is_locked = sqlx::query_scalar::<_, bool>(
        "SELECT COALESCE((SELECT locked_until > now() FROM auth_failures WHERE normalized_email = $1), FALSE)",
    )
    .bind(&email)
    .fetch_one(pool)
    .await?;
    if is_locked {
        return Err(AuthError::RateLimited);
    }

    let user = sqlx::query_as::<_, LoginUser>(
        "SELECT u.id, u.display_name, u.password_hash, u.status, u.must_change_password, m.organization_id \
         FROM users u \
         JOIN organization_memberships m ON m.user_id = u.id \
         JOIN organizations o ON o.id = m.organization_id \
         WHERE lower(u.email) = $1 AND u.status = 'active' AND m.status = 'active' \
           AND o.status = 'active' AND (m.valid_until IS NULL OR m.valid_until > now()) \
         LIMIT 1",
    )
    .bind(&email)
    .fetch_optional(pool)
    .await?;

    let password_matches = match &user {
        Some(user) => verify_password(&request.password, &user.password_hash).unwrap_or(false),
        None => {
            let dummy_hash = DUMMY_PASSWORD_HASH.get_or_init(|| {
                hash_password("not-a-real-account-password").expect("valid dummy password hash")
            });
            let _ = verify_password(&request.password, dummy_hash);
            false
        }
    };

    let Some(user) = user.filter(|user| user.status == "active" && password_matches) else {
        let failures = sqlx::query_scalar::<_, i32>(
            "INSERT INTO auth_failures (normalized_email, failure_count, window_started_at) \
             VALUES ($1, 1, now()) \
             ON CONFLICT (normalized_email) DO UPDATE SET \
               failure_count = CASE \
                 WHEN auth_failures.window_started_at <= now() - interval '15 minutes' THEN 1 \
                 ELSE auth_failures.failure_count + 1 \
               END, \
               window_started_at = CASE \
                 WHEN auth_failures.window_started_at <= now() - interval '15 minutes' THEN now() \
                 ELSE auth_failures.window_started_at \
               END, \
               locked_until = CASE \
                 WHEN auth_failures.window_started_at <= now() - interval '15 minutes' THEN NULL \
                 WHEN auth_failures.failure_count + 1 >= 5 THEN now() + interval '15 minutes' \
                 ELSE auth_failures.locked_until \
               END \
             RETURNING failure_count",
        )
        .bind(&email)
        .fetch_one(pool)
        .await?;

        return if failures >= 5 {
            Err(AuthError::RateLimited)
        } else {
            Err(AuthError::Unauthorized)
        };
    };

    sqlx::query("DELETE FROM auth_failures WHERE normalized_email = $1")
        .bind(&email)
        .execute(pool)
        .await?;

    let token = new_session_token();
    let token_hash = token_digest(&token);
    let expires_at = Utc::now() + Duration::seconds(ttl_seconds);
    let mut transaction = pool.begin().await?;
    sqlx::query("INSERT INTO user_sessions (token_hash, user_id, expires_at) VALUES ($1, $2, $3)")
        .bind(&token_hash)
        .bind(user.id)
        .bind(expires_at)
        .execute(&mut *transaction)
        .await?;
    sqlx::query(
        "INSERT INTO audit_events (id, organization_id, actor_user_id, action, entity_type, entity_id) \
         VALUES ($1, $2, $3, 'auth.session.created', 'user', $4)",
    )
    .bind(Uuid::new_v4())
    .bind(user.organization_id)
    .bind(user.id)
    .bind(user.id.to_string())
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;

    Ok(SessionResponse {
        access_token: token,
        token_type: "Bearer",
        expires_at,
        user_id: user.id,
        display_name: user.display_name,
        must_change_password: user.must_change_password,
    })
}

static DUMMY_PASSWORD_HASH: OnceLock<String> = OnceLock::new();

pub async fn authenticate_token(pool: &PgPool, token: &str) -> Result<AuthPrincipal, AuthError> {
    let token_hash = token_digest(token);
    let principal = sqlx::query_as::<_, PrincipalRow>(
        "SELECT u.id AS user_id, m.organization_id, u.must_change_password \
         FROM user_sessions s \
         JOIN users u ON u.id = s.user_id \
         JOIN organization_memberships m ON m.user_id = u.id \
         JOIN organizations o ON o.id = m.organization_id \
         WHERE s.token_hash = $1 AND s.revoked_at IS NULL AND s.expires_at > now() \
           AND u.status = 'active' AND m.status = 'active' AND o.status = 'active' \
           AND (m.valid_until IS NULL OR m.valid_until > now()) \
         LIMIT 1",
    )
    .bind(&token_hash)
    .fetch_optional(pool)
    .await?
    .ok_or(AuthError::Unauthorized)?;

    Ok(AuthPrincipal {
        user_id: principal.user_id,
        organization_id: principal.organization_id,
        must_change_password: principal.must_change_password,
        token_hash,
    })
}

pub async fn revoke_session(pool: &PgPool, principal: &AuthPrincipal) -> Result<(), AuthError> {
    let mut transaction = pool.begin().await?;
    sqlx::query(
        "UPDATE user_sessions SET revoked_at = now() WHERE token_hash = $1 AND revoked_at IS NULL",
    )
    .bind(&principal.token_hash)
    .execute(&mut *transaction)
    .await?;
    sqlx::query(
        "INSERT INTO audit_events (id, organization_id, actor_user_id, action, entity_type, entity_id) \
         VALUES ($1, $2, $3, 'auth.session.revoked', 'user', $4)",
    )
    .bind(Uuid::new_v4())
    .bind(principal.organization_id)
    .bind(principal.user_id)
    .bind(principal.user_id.to_string())
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(())
}

pub async fn change_password(
    pool: &PgPool,
    principal: &AuthPrincipal,
    current_password: &str,
    new_password: &str,
) -> Result<(), AuthError> {
    if !validate_password(new_password) {
        return Err(AuthError::WeakPassword);
    }
    let password_hash = sqlx::query_scalar::<_, String>(
        "SELECT password_hash FROM users WHERE id = $1 AND status = 'active'",
    )
    .bind(principal.user_id)
    .fetch_optional(pool)
    .await?
    .ok_or(AuthError::Unauthorized)?;
    if !verify_password(current_password, &password_hash).unwrap_or(false) {
        return Err(AuthError::Unauthorized);
    }
    let new_hash = hash_password(new_password).map_err(|_| AuthError::WeakPassword)?;

    let mut transaction = pool.begin().await?;
    sqlx::query(
        "UPDATE users SET password_hash = $2, must_change_password = FALSE, updated_at = now() WHERE id = $1",
    )
    .bind(principal.user_id)
    .bind(new_hash)
    .execute(&mut *transaction)
    .await?;
    sqlx::query(
        "UPDATE user_sessions SET revoked_at = now() \
         WHERE user_id = $1 AND token_hash <> $2 AND revoked_at IS NULL",
    )
    .bind(principal.user_id)
    .bind(&principal.token_hash)
    .execute(&mut *transaction)
    .await?;
    sqlx::query(
        "INSERT INTO audit_events (id, organization_id, actor_user_id, action, entity_type, entity_id) \
         VALUES ($1, $2, $3, 'user.password.changed', 'user', $4)",
    )
    .bind(Uuid::new_v4())
    .bind(principal.organization_id)
    .bind(principal.user_id)
    .bind(principal.user_id.to_string())
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_hash_verifies_only_the_original_password() {
        let encoded = hash_password("correct horse battery staple").unwrap();

        assert!(verify_password("correct horse battery staple", &encoded).unwrap());
        assert!(!verify_password("different password", &encoded).unwrap());
        assert!(!encoded.contains("correct horse battery staple"));
    }

    #[test]
    fn password_validation_applies_length_bounds() {
        assert!(!validate_password("short"));
        assert!(validate_password("twelve chars"));
        assert!(!validate_password(&"a".repeat(MAX_PASSWORD_LENGTH + 1)));
    }

    #[test]
    fn session_tokens_are_unpredictable_and_only_the_digest_is_persisted() {
        let first = new_session_token();
        let second = new_session_token();

        assert_ne!(first, second);
        assert_eq!(token_digest(&first).len(), 32);
        assert_ne!(token_digest(&first), first.as_bytes());
    }
}
