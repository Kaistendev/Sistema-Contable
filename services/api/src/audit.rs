use axum::{
    Json, Router,
    extract::{Extension, Path, Query, State},
    routing::get,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    ApiState,
    auth::AuthPrincipal,
    error::ApiError,
    platform::{database_error, require_company_permission, require_organization_permission},
};

#[derive(Debug, Deserialize)]
pub struct AuditFilters {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub actor_user_id: Option<Uuid>,
    pub action: Option<String>,
    pub entity_type: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct AuditEventResponse {
    pub id: Uuid,
    pub company_id: Option<Uuid>,
    pub actor_user_id: Option<Uuid>,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<String>,
    pub reason: Option<String>,
    pub occurred_at: DateTime<Utc>,
    pub details: Value,
}

pub fn routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/api/v1/companies/{company_id}/audit-events",
            get(company_audit_events),
        )
        .route(
            "/api/v1/organization/audit-events",
            get(organization_audit_events),
        )
}

pub async fn company_audit_events(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Query(filters): Query<AuditFilters>,
) -> Result<Json<Vec<AuditEventResponse>>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.audit.view").await?;
    let (limit, offset) = validate_filters(&filters)?;
    let events = fetch_events(
        state.pool(),
        Some(principal.organization_id),
        Some(company_id),
        &filters,
        limit,
        offset,
    )
    .await?;

    Ok(Json(events))
}

pub async fn organization_audit_events(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Query(filters): Query<AuditFilters>,
) -> Result<Json<Vec<AuditEventResponse>>, ApiError> {
    require_organization_permission(state.pool(), &principal, "organization.users.manage").await?;
    let (limit, offset) = validate_filters(&filters)?;
    let events = fetch_events(
        state.pool(),
        Some(principal.organization_id),
        None,
        &filters,
        limit,
        offset,
    )
    .await?;

    Ok(Json(events))
}

fn validate_filters(filters: &AuditFilters) -> Result<(i64, i64), ApiError> {
    let limit = filters.limit.unwrap_or(50);
    let offset = filters.offset.unwrap_or(0);
    if !(1..=100).contains(&limit)
        || !(0..=1_000_000).contains(&offset)
        || filters
            .action
            .as_ref()
            .is_some_and(|value| value.len() > 100)
        || filters
            .entity_type
            .as_ref()
            .is_some_and(|value| value.len() > 100)
    {
        return Err(ApiError::Validation("Audit filters are invalid."));
    }
    Ok((limit, offset))
}

async fn fetch_events(
    pool: &PgPool,
    organization_id: Option<Uuid>,
    company_id: Option<Uuid>,
    filters: &AuditFilters,
    limit: i64,
    offset: i64,
) -> Result<Vec<AuditEventResponse>, ApiError> {
    sqlx::query_as::<_, AuditEventResponse>(
        "SELECT id, company_id, actor_user_id, action, entity_type, entity_id, reason, occurred_at, details \
         FROM audit_events WHERE organization_id = $1 \
           AND ($2::uuid IS NULL OR company_id = $2) \
           AND ($3::uuid IS NULL OR actor_user_id = $3) \
           AND ($4::text IS NULL OR action = $4) \
           AND ($5::text IS NULL OR entity_type = $5) \
         ORDER BY occurred_at DESC, id DESC LIMIT $6 OFFSET $7",
    )
    .bind(organization_id)
    .bind(company_id)
    .bind(filters.actor_user_id)
    .bind(filters.action.as_deref())
    .bind(filters.entity_type.as_deref())
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
    .map_err(database_error)
}
