use axum::{Json, http::StatusCode, response::IntoResponse};
use serde::Serialize;
use uuid::Uuid;

#[derive(Debug)]
pub enum ApiError {
    Unauthorized,
    TooManyRequests,
    PasswordChangeRequired,
    Forbidden,
    NotFound,
    Validation(&'static str),
    Conflict,
    Internal,
}

#[derive(Serialize)]
struct ErrorResponse {
    code: &'static str,
    message: &'static str,
    correlation_id: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        let (status, code, message) = match self {
            Self::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "Authentication is required or invalid.",
            ),
            Self::TooManyRequests => (
                StatusCode::TOO_MANY_REQUESTS,
                "too_many_requests",
                "Too many attempts. Try again later.",
            ),
            Self::PasswordChangeRequired => (
                StatusCode::FORBIDDEN,
                "password_change_required",
                "Change your temporary password before continuing.",
            ),
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                "forbidden",
                "The action is not permitted.",
            ),
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "The requested resource was not found.",
            ),
            Self::Validation(message) => (StatusCode::UNPROCESSABLE_ENTITY, "validation", message),
            Self::Conflict => (
                StatusCode::CONFLICT,
                "conflict",
                "The request conflicts with the current state.",
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                "The request could not be completed.",
            ),
        };

        (
            status,
            Json(ErrorResponse {
                code,
                message,
                correlation_id: Uuid::new_v4().to_string(),
            }),
        )
            .into_response()
    }
}
