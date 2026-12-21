mod accounts;
mod adjustments;
mod audit;
mod auth;
mod commercial;
pub mod error;
mod journal;
mod phase_six;
mod platform;
mod reports;
mod setup;
mod treasury;
pub use auth::{hash_password, validate_password};

use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Extension, Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use uuid::Uuid;

use crate::{
    auth::{AuthError, AuthPrincipal, LoginRequest, SessionResponse},
    error::ApiError,
};

#[derive(Clone)]
pub struct ApiState {
    pool: PgPool,
}

impl ApiState {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub(crate) fn pool(&self) -> &PgPool {
        &self.pool
    }
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
}

pub fn router(state: ApiState) -> Router {
    let protected = platform::routes()
        .merge(adjustments::routes())
        .merge(accounts::routes())
        .merge(commercial::routes())
        .merge(treasury::routes())
        .merge(reports::routes())
        .merge(phase_six::routes())
        .merge(journal::routes())
        .merge(audit::routes())
        .merge(setup::routes())
        .route("/api/v1/users/me", get(current_user))
        .route("/api/v1/users/me/password", post(change_password_route))
        .route("/api/v1/auth/sessions/current", delete(end_session))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_auth));

    Router::new()
        .route("/api/v1/health/live", get(liveness))
        .route("/api/v1/health/ready", get(readiness))
        .route("/api/v1/auth/sessions", post(create_session))
        .merge(protected)
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(
            CorsLayer::new()
                .allow_origin([
                    HeaderValue::from_static("tauri://localhost"),
                    HeaderValue::from_static("http://tauri.localhost"),
                    HeaderValue::from_static("https://tauri.localhost"),
                    HeaderValue::from_static("http://localhost:5173"),
                ])
                .allow_methods([
                    Method::GET,
                    Method::POST,
                    Method::PUT,
                    Method::PATCH,
                    Method::DELETE,
                ])
                .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]),
        )
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn liveness() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}

async fn readiness(State(state): State<ApiState>) -> Result<Json<HealthResponse>, StatusCode> {
    sqlx::query("SELECT 1")
        .execute(&state.pool)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;

    Ok(Json(HealthResponse { status: "ready" }))
}

async fn create_session(
    State(state): State<ApiState>,
    Json(request): Json<LoginRequest>,
) -> Result<Json<SessionResponse>, ApiError> {
    let ttl_seconds = std::env::var("SESSION_TTL_SECONDS")
        .ok()
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| (300..=86_400).contains(value))
        .unwrap_or(28_800);

    match auth::create_session(state.pool(), request, ttl_seconds).await {
        Ok(session) => Ok(Json(session)),
        Err(AuthError::Unauthorized) => Err(ApiError::Unauthorized),
        Err(AuthError::RateLimited) => Err(ApiError::TooManyRequests),
        Err(AuthError::WeakPassword) => Err(ApiError::Validation("Password is invalid.")),
        Err(AuthError::Database(error)) => {
            tracing::error!(%error, "login failed due to a database error");
            Err(ApiError::Internal)
        }
    }
}

async fn end_session(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
) -> Result<StatusCode, ApiError> {
    auth::revoke_session(state.pool(), &principal)
        .await
        .map_err(|error| {
            tracing::error!(%error, "session revocation failed");
            ApiError::Internal
        })?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, FromRow)]
struct CurrentUser {
    id: Uuid,
    email: String,
    display_name: String,
    must_change_password: bool,
}

async fn current_user(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
) -> Result<Json<CurrentUser>, ApiError> {
    let user = sqlx::query_as::<_, CurrentUser>(
        "SELECT id, email, display_name, must_change_password FROM users WHERE id = $1 AND status = 'active'",
    )
    .bind(principal.user_id)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| {
        tracing::error!(%error, "current user lookup failed");
        ApiError::Internal
    })?
    .ok_or(ApiError::NotFound)?;

    Ok(Json(user))
}

#[derive(Deserialize)]
struct ChangePasswordRequest {
    current_password: String,
    new_password: String,
}

async fn change_password_route(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Json(request): Json<ChangePasswordRequest>,
) -> Result<StatusCode, ApiError> {
    match auth::change_password(
        state.pool(),
        &principal,
        &request.current_password,
        &request.new_password,
    )
    .await
    {
        Ok(()) => Ok(StatusCode::NO_CONTENT),
        Err(AuthError::Unauthorized) => Err(ApiError::Unauthorized),
        Err(AuthError::WeakPassword) => Err(ApiError::Validation(
            "Password must contain 12 to 1024 characters.",
        )),
        Err(AuthError::RateLimited) => Err(ApiError::TooManyRequests),
        Err(AuthError::Database(error)) => {
            tracing::error!(%error, "password change failed");
            Err(ApiError::Internal)
        }
    }
}

async fn require_auth(
    State(state): State<ApiState>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .filter(|token| !token.is_empty() && token.len() <= 256);

    let Some(token) = token else {
        return ApiError::Unauthorized.into_response();
    };

    match auth::authenticate_token(state.pool(), token).await {
        Ok(principal) => {
            let path = request.uri().path();
            if principal.must_change_password
                && ![
                    "/api/v1/users/me",
                    "/api/v1/users/me/password",
                    "/api/v1/auth/sessions/current",
                ]
                .contains(&path)
            {
                return ApiError::PasswordChangeRequired.into_response();
            }
            request.extensions_mut().insert(principal);
            next.run(request).await
        }
        Err(AuthError::Unauthorized) => ApiError::Unauthorized.into_response(),
        Err(AuthError::RateLimited) => ApiError::Unauthorized.into_response(),
        Err(AuthError::WeakPassword) => ApiError::Unauthorized.into_response(),
        Err(AuthError::Database(error)) => {
            tracing::error!(%error, "session validation failed");
            ApiError::Internal.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request};
    use sqlx::postgres::PgPoolOptions;
    use tower::ServiceExt;

    use super::*;

    fn test_router() -> Router {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://test:test@127.0.0.1:1/test")
            .unwrap();
        router(ApiState::new(pool))
    }

    #[tokio::test]
    async fn protected_routes_reject_missing_bearer_token_without_database_access() {
        let response = test_router()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/companies")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn liveness_endpoint_does_not_depend_on_database_availability() {
        let response = test_router()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/health/live")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }
}
