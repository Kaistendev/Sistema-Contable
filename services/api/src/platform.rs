use axum::{
    Json, Router,
    extract::{Extension, Path, State},
    routing::{get, put},
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{ApiState, auth::AuthPrincipal, error::ApiError, hash_password, validate_password};

#[derive(Debug, Deserialize)]
pub struct CreateCompanyRequest {
    pub legal_name: String,
    pub trade_name: Option<String>,
    pub tax_identifier: Option<String>,
    pub accounting_framework: Option<String>,
    pub entity_classification: Option<String>,
    pub tax_profile: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCompanyRequest {
    pub legal_name: Option<String>,
    pub trade_name: Option<String>,
    pub tax_identifier: Option<String>,
    pub accounting_framework: Option<String>,
    pub entity_classification: Option<String>,
    pub tax_profile: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct CompanyResponse {
    pub id: Uuid,
    pub legal_name: String,
    pub trade_name: Option<String>,
    pub tax_identifier: Option<String>,
    pub country_code: String,
    pub functional_currency_code: Option<String>,
    pub accounting_framework: Option<String>,
    pub entity_classification: Option<String>,
    pub tax_profile: Option<String>,
    pub status: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub email: String,
    pub display_name: String,
    pub initial_password: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserRequest {
    pub display_name: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct UserResponse {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub status: String,
    pub must_change_password: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateRoleRequest {
    pub code: String,
    pub name: String,
    pub permissions: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct SetRolePermissionsRequest {
    pub permissions: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct SetOrganizationRolesRequest {
    pub role_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct SetCompanyRolesRequest {
    pub role_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct AddCompanyMemberRequest {
    pub user_id: Uuid,
    pub role_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct CompanyMemberResponse {
    pub user_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct RoleResponse {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub is_system: bool,
    pub permissions: Vec<String>,
}

pub fn routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/api/v1/companies",
            get(list_companies).post(create_company),
        )
        .route(
            "/api/v1/companies/{company_id}",
            get(get_company).patch(update_company),
        )
        .route(
            "/api/v1/companies/{company_id}/members",
            get(list_company_members).post(add_company_member),
        )
        .route(
            "/api/v1/companies/{company_id}/members/{user_id}/roles",
            put(set_company_roles),
        )
        .route("/api/v1/users", get(list_users).post(create_user))
        .route("/api/v1/users/{user_id}", axum::routing::patch(update_user))
        .route("/api/v1/roles", get(list_roles).post(create_role))
        .route(
            "/api/v1/roles/{role_id}/permissions",
            put(set_role_permissions),
        )
        .route(
            "/api/v1/organization/members/{user_id}/roles",
            put(set_organization_roles),
        )
}

pub async fn list_companies(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
) -> Result<Json<Vec<CompanyResponse>>, ApiError> {
    let rows = sqlx::query_as::<_, CompanyResponse>(
        "SELECT c.id, c.legal_name, c.trade_name, c.tax_identifier, c.country_code, \
                c.functional_currency_code, c.accounting_framework, c.entity_classification, \
                c.tax_profile, c.status \
         FROM companies c \
         WHERE c.organization_id = $1 AND c.status <> 'inactive' AND ( \
           EXISTS (SELECT 1 FROM organization_role_assignments ora \
             JOIN role_permissions rp ON rp.organization_id = ora.organization_id AND rp.role_id = ora.role_id \
             WHERE ora.organization_id = c.organization_id AND ora.user_id = $2 AND ora.revoked_at IS NULL \
               AND rp.permission_code = 'company.view') \
           OR EXISTS (SELECT 1 FROM company_role_assignments cra \
             JOIN role_permissions rp ON rp.organization_id = cra.organization_id AND rp.role_id = cra.role_id \
             WHERE cra.organization_id = c.organization_id AND cra.company_id = c.id AND cra.user_id = $2 \
               AND rp.permission_code = 'company.view' AND cra.valid_from <= now() \
               AND (cra.valid_until IS NULL OR cra.valid_until > now())) \
         ) ORDER BY c.legal_name",
    )
    .bind(principal.organization_id)
    .bind(principal.user_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;

    Ok(Json(rows))
}

pub async fn create_company(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Json(request): Json<CreateCompanyRequest>,
) -> Result<(axum::http::StatusCode, Json<CompanyResponse>), ApiError> {
    require_organization_permission(state.pool(), &principal, "organization.companies.manage")
        .await?;
    let legal_name = request.legal_name.trim();
    if legal_name.is_empty() || legal_name.len() > 300 {
        return Err(ApiError::Validation(
            "Legal name is required and must be at most 300 bytes.",
        ));
    }

    let company_id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let company = sqlx::query_as::<_, CompanyResponse>(
        "INSERT INTO companies (id, organization_id, legal_name, trade_name, tax_identifier, \
                                accounting_framework, entity_classification, tax_profile) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         RETURNING id, legal_name, trade_name, tax_identifier, country_code, functional_currency_code, \
                   accounting_framework, entity_classification, tax_profile, status",
    )
    .bind(company_id)
    .bind(principal.organization_id)
    .bind(legal_name)
    .bind(request.trade_name.as_deref())
    .bind(request.tax_identifier.as_deref())
    .bind(request.accounting_framework.as_deref())
    .bind(request.entity_classification.as_deref())
    .bind(request.tax_profile.as_deref())
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;

    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "company.created",
        "company",
        Some(company_id.to_string()),
        serde_json::json!({"fields": ["legal_name", "trade_name", "tax_identifier"]}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    Ok((axum::http::StatusCode::CREATED, Json(company)))
}

pub async fn get_company(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<CompanyResponse>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.view").await?;
    let company = fetch_company(state.pool(), principal.organization_id, company_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(company))
}

pub async fn update_company(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(request): Json<UpdateCompanyRequest>,
) -> Result<Json<CompanyResponse>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.configuration.manage",
    )
    .await?;
    if request
        .legal_name
        .as_ref()
        .is_some_and(|name| name.trim().is_empty())
        || request
            .status
            .as_deref()
            .is_some_and(|status| !["active", "suspended", "inactive"].contains(&status))
    {
        return Err(ApiError::Validation("Company fields are invalid."));
    }
    if request.legal_name.is_none()
        && request.trade_name.is_none()
        && request.tax_identifier.is_none()
        && request.accounting_framework.is_none()
        && request.entity_classification.is_none()
        && request.tax_profile.is_none()
        && request.status.is_none()
    {
        return Err(ApiError::Validation(
            "At least one company field must be provided.",
        ));
    }

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let company = sqlx::query_as::<_, CompanyResponse>(
        "UPDATE companies SET legal_name = COALESCE($3, legal_name), \
             trade_name = COALESCE($4, trade_name), tax_identifier = COALESCE($5, tax_identifier), \
             accounting_framework = COALESCE($6, accounting_framework), \
             entity_classification = COALESCE($7, entity_classification), tax_profile = COALESCE($8, tax_profile), \
             status = COALESCE($9, status), updated_at = now() \
         WHERE organization_id = $1 AND id = $2 \
         RETURNING id, legal_name, trade_name, tax_identifier, country_code, functional_currency_code, \
                   accounting_framework, entity_classification, tax_profile, status",
    )
    .bind(principal.organization_id)
    .bind(company_id)
    .bind(request.legal_name.as_deref().map(str::trim))
    .bind(request.trade_name.as_deref())
    .bind(request.tax_identifier.as_deref())
    .bind(request.accounting_framework.as_deref())
    .bind(request.entity_classification.as_deref())
    .bind(request.tax_profile.as_deref())
    .bind(request.status.as_deref())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;

    let changed_fields = [
        request.legal_name.as_ref().map(|_| "legal_name"),
        request.trade_name.as_ref().map(|_| "trade_name"),
        request.tax_identifier.as_ref().map(|_| "tax_identifier"),
        request
            .accounting_framework
            .as_ref()
            .map(|_| "accounting_framework"),
        request
            .entity_classification
            .as_ref()
            .map(|_| "entity_classification"),
        request.tax_profile.as_ref().map(|_| "tax_profile"),
        request.status.as_ref().map(|_| "status"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "company.updated",
        "company",
        Some(company_id.to_string()),
        serde_json::json!({"fields": changed_fields}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    Ok(Json(company))
}

async fn fetch_company(
    pool: &PgPool,
    organization_id: Uuid,
    company_id: Uuid,
) -> Result<Option<CompanyResponse>, ApiError> {
    sqlx::query_as::<_, CompanyResponse>(
        "SELECT id, legal_name, trade_name, tax_identifier, country_code, functional_currency_code, \
                accounting_framework, entity_classification, tax_profile, status \
         FROM companies WHERE organization_id = $1 AND id = $2",
    )
    .bind(organization_id)
    .bind(company_id)
    .fetch_optional(pool)
    .await
    .map_err(database_error)
}

pub async fn require_organization_permission(
    pool: &PgPool,
    principal: &AuthPrincipal,
    permission: &str,
) -> Result<(), ApiError> {
    let allowed = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM organization_role_assignments ora \
         JOIN organization_memberships m ON m.organization_id = ora.organization_id AND m.user_id = ora.user_id \
         JOIN role_permissions rp ON rp.organization_id = ora.organization_id AND rp.role_id = ora.role_id \
         WHERE ora.organization_id = $1 AND ora.user_id = $2 AND ora.revoked_at IS NULL \
           AND rp.permission_code = $3 \
           AND m.status = 'active' AND (m.valid_until IS NULL OR m.valid_until > now()))",
    )
    .bind(principal.organization_id)
    .bind(principal.user_id)
    .bind(permission)
    .fetch_one(pool)
    .await
    .map_err(database_error)?;

    if allowed {
        Ok(())
    } else {
        Err(ApiError::Forbidden)
    }
}

pub async fn require_company_permission(
    pool: &PgPool,
    principal: &AuthPrincipal,
    company_id: Uuid,
    permission: &str,
) -> Result<(), ApiError> {
    let allowed = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM companies c \
         JOIN organization_memberships m ON m.organization_id = c.organization_id AND m.user_id = $2 \
         WHERE c.id = $1 AND c.organization_id = $3 AND c.status = 'active' \
           AND m.status = 'active' AND (m.valid_until IS NULL OR m.valid_until > now()) \
           AND ( \
             EXISTS (SELECT 1 FROM organization_role_assignments ora \
               JOIN role_permissions rp ON rp.organization_id = ora.organization_id AND rp.role_id = ora.role_id \
               WHERE ora.organization_id = c.organization_id AND ora.user_id = $2 AND ora.revoked_at IS NULL \
                 AND rp.permission_code = $4) \
             OR EXISTS (SELECT 1 FROM company_role_assignments cra \
               JOIN role_permissions rp ON rp.organization_id = cra.organization_id AND rp.role_id = cra.role_id \
               WHERE cra.organization_id = c.organization_id AND cra.company_id = c.id AND cra.user_id = $2 \
                 AND rp.permission_code = $4 AND cra.valid_from <= now() \
                 AND (cra.valid_until IS NULL OR cra.valid_until > now())) \
           ))",
    )
    .bind(company_id)
    .bind(principal.user_id)
    .bind(principal.organization_id)
    .bind(permission)
    .fetch_one(pool)
    .await
    .map_err(database_error)?;

    if allowed {
        Ok(())
    } else {
        Err(ApiError::NotFound)
    }
}

pub async fn write_audit_event(
    transaction: &mut Transaction<'_, Postgres>,
    organization_id: Uuid,
    company_id: Option<Uuid>,
    actor_user_id: Option<Uuid>,
    action: &str,
    entity_type: &str,
    entity_id: Option<String>,
    details: serde_json::Value,
) -> Result<(), sqlx::Error> {
    write_audit_event_with_reason(
        transaction,
        organization_id,
        company_id,
        actor_user_id,
        action,
        entity_type,
        entity_id,
        None,
        details,
    )
    .await
}

pub async fn write_audit_event_with_reason(
    transaction: &mut Transaction<'_, Postgres>,
    organization_id: Uuid,
    company_id: Option<Uuid>,
    actor_user_id: Option<Uuid>,
    action: &str,
    entity_type: &str,
    entity_id: Option<String>,
    reason: Option<&str>,
    details: serde_json::Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO audit_events (id, organization_id, company_id, actor_user_id, action, entity_type, entity_id, reason, details) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(Uuid::new_v4())
    .bind(organization_id)
    .bind(company_id)
    .bind(actor_user_id)
    .bind(action)
    .bind(entity_type)
    .bind(entity_id)
    .bind(reason)
    .bind(details)
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

pub(crate) fn database_error(error: sqlx::Error) -> ApiError {
    if let sqlx::Error::Database(database_error) = &error {
        match database_error.code().as_deref() {
            Some("23505") => return ApiError::Conflict,
            Some("23503" | "23514") => {
                return ApiError::Validation("A referenced record or field is invalid.");
            }
            _ => {}
        }
    }

    tracing::error!(%error, "database operation failed");
    ApiError::Internal
}

pub async fn list_users(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
) -> Result<Json<Vec<UserResponse>>, ApiError> {
    require_organization_permission(state.pool(), &principal, "organization.users.manage").await?;
    let users = sqlx::query_as::<_, UserResponse>(
        "SELECT u.id, u.email, u.display_name, u.status, u.must_change_password \
         FROM users u JOIN organization_memberships m ON m.user_id = u.id \
         WHERE m.organization_id = $1 ORDER BY u.email",
    )
    .bind(principal.organization_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;

    Ok(Json(users))
}

pub async fn create_user(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Json(request): Json<CreateUserRequest>,
) -> Result<(axum::http::StatusCode, Json<UserResponse>), ApiError> {
    require_organization_permission(state.pool(), &principal, "organization.users.manage").await?;

    let email = request.email.trim().to_ascii_lowercase();
    let display_name = request.display_name.trim();
    if email.is_empty()
        || email.len() > 254
        || !email.contains('@')
        || email.chars().any(char::is_whitespace)
        || display_name.is_empty()
        || display_name.len() > 200
        || !validate_password(&request.initial_password)
    {
        return Err(ApiError::Validation(
            "User fields or initial password are invalid.",
        ));
    }
    let password_hash = hash_password(&request.initial_password).map_err(|error| {
        tracing::error!(%error, "password hashing failed");
        ApiError::Internal
    })?;
    let user_id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query(
        "INSERT INTO users (id, email, display_name, password_hash, must_change_password) \
         VALUES ($1, $2, $3, $4, TRUE)",
    )
    .bind(user_id)
    .bind(&email)
    .bind(display_name)
    .bind(password_hash)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    sqlx::query("INSERT INTO organization_memberships (organization_id, user_id) VALUES ($1, $2)")
        .bind(principal.organization_id)
        .bind(user_id)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        None,
        Some(principal.user_id),
        "user.created",
        "user",
        Some(user_id.to_string()),
        serde_json::json!({"fields": ["email", "display_name"]}),
    )
    .await
    .map_err(database_error)?;
    let user = sqlx::query_as::<_, UserResponse>(
        "SELECT id, email, display_name, status, must_change_password FROM users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    Ok((axum::http::StatusCode::CREATED, Json(user)))
}

pub async fn update_user(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(user_id): Path<Uuid>,
    Json(request): Json<UpdateUserRequest>,
) -> Result<Json<UserResponse>, ApiError> {
    require_organization_permission(state.pool(), &principal, "organization.users.manage").await?;
    if request
        .status
        .as_deref()
        .is_some_and(|status| !["active", "suspended", "inactive"].contains(&status))
        || request
            .display_name
            .as_ref()
            .is_some_and(|name| name.trim().is_empty() || name.len() > 200)
        || (request.status.is_none() && request.display_name.is_none())
    {
        return Err(ApiError::Validation("User fields are invalid."));
    }

    let is_active_admin = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM organization_role_assignments ora \
         JOIN role_permissions rp ON rp.organization_id = ora.organization_id AND rp.role_id = ora.role_id \
         JOIN users u ON u.id = ora.user_id \
         WHERE ora.organization_id = $1 AND ora.user_id = $2 AND ora.revoked_at IS NULL \
           AND rp.permission_code = 'organization.users.manage' AND u.status = 'active')",
    )
    .bind(principal.organization_id)
    .bind(user_id)
    .fetch_one(state.pool())
    .await
    .map_err(database_error)?;
    if is_active_admin
        && request
            .status
            .as_deref()
            .is_some_and(|status| status != "active")
    {
        let other_admin_exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM organization_role_assignments ora \
             JOIN role_permissions rp ON rp.organization_id = ora.organization_id AND rp.role_id = ora.role_id \
             JOIN users u ON u.id = ora.user_id \
             WHERE ora.organization_id = $1 AND ora.user_id <> $2 AND ora.revoked_at IS NULL \
               AND rp.permission_code = 'organization.users.manage' AND u.status = 'active')",
        )
        .bind(principal.organization_id)
        .bind(user_id)
        .fetch_one(state.pool())
        .await
        .map_err(database_error)?;
        if !other_admin_exists {
            return Err(ApiError::Conflict);
        }
    }

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let user = sqlx::query_as::<_, UserResponse>(
        "UPDATE users u SET display_name = COALESCE($3, u.display_name), \
             status = COALESCE($4, u.status), updated_at = now() \
         WHERE u.id = $2 AND EXISTS (SELECT 1 FROM organization_memberships m \
           WHERE m.organization_id = $1 AND m.user_id = u.id) \
         RETURNING u.id, u.email, u.display_name, u.status, u.must_change_password",
    )
    .bind(principal.organization_id)
    .bind(user_id)
    .bind(request.display_name.as_deref().map(str::trim))
    .bind(request.status.as_deref())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if user.status != "active" {
        sqlx::query(
            "UPDATE user_sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(user_id)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    }
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        None,
        Some(principal.user_id),
        "user.updated",
        "user",
        Some(user_id.to_string()),
        serde_json::json!({
            "display_name_changed": request.display_name.is_some(),
            "status_changed": request.status.is_some()
        }),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    Ok(Json(user))
}

pub async fn list_roles(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
) -> Result<Json<Vec<RoleResponse>>, ApiError> {
    require_organization_permission(state.pool(), &principal, "organization.roles.manage").await?;
    let roles = sqlx::query_as::<_, RoleResponse>(
        "SELECT r.id, r.code, r.name, r.is_system, \
           COALESCE(array_agg(rp.permission_code ORDER BY rp.permission_code) \
             FILTER (WHERE rp.permission_code IS NOT NULL), ARRAY[]::TEXT[]) AS permissions \
         FROM roles r LEFT JOIN role_permissions rp \
           ON rp.organization_id = r.organization_id AND rp.role_id = r.id \
         WHERE r.organization_id = $1 GROUP BY r.id ORDER BY r.name",
    )
    .bind(principal.organization_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;

    Ok(Json(roles))
}

pub async fn create_role(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Json(request): Json<CreateRoleRequest>,
) -> Result<(axum::http::StatusCode, Json<RoleResponse>), ApiError> {
    require_organization_permission(state.pool(), &principal, "organization.roles.manage").await?;
    let code = request.code.trim().to_ascii_lowercase();
    let name = request.name.trim();
    if code.is_empty()
        || code.len() > 50
        || !code.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
        })
        || name.is_empty()
        || name.len() > 120
    {
        return Err(ApiError::Validation("Role code or name is invalid."));
    }
    let permissions = normalize_permissions(request.permissions)?;
    validate_permissions(state.pool(), &permissions).await?;

    let role_id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query("INSERT INTO roles (id, organization_id, code, name) VALUES ($1, $2, $3, $4)")
        .bind(role_id)
        .bind(principal.organization_id)
        .bind(&code)
        .bind(name)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    insert_role_permissions(
        &mut transaction,
        principal.organization_id,
        role_id,
        &permissions,
    )
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        None,
        Some(principal.user_id),
        "role.created",
        "role",
        Some(role_id.to_string()),
        serde_json::json!({"code": code, "permission_count": permissions.len()}),
    )
    .await
    .map_err(database_error)?;
    let role = fetch_role(&mut transaction, principal.organization_id, role_id)
        .await
        .map_err(database_error)?
        .ok_or(ApiError::NotFound)?;
    transaction.commit().await.map_err(database_error)?;

    Ok((axum::http::StatusCode::CREATED, Json(role)))
}

pub async fn set_role_permissions(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(role_id): Path<Uuid>,
    Json(request): Json<SetRolePermissionsRequest>,
) -> Result<Json<RoleResponse>, ApiError> {
    require_organization_permission(state.pool(), &principal, "organization.roles.manage").await?;
    let permissions = normalize_permissions(request.permissions)?;
    validate_permissions(state.pool(), &permissions).await?;
    let is_system = sqlx::query_scalar::<_, bool>(
        "SELECT is_system FROM roles WHERE organization_id = $1 AND id = $2",
    )
    .bind(principal.organization_id)
    .bind(role_id)
    .fetch_optional(state.pool())
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if is_system {
        return Err(ApiError::Conflict);
    }

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query("DELETE FROM role_permissions WHERE organization_id = $1 AND role_id = $2")
        .bind(principal.organization_id)
        .bind(role_id)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    insert_role_permissions(
        &mut transaction,
        principal.organization_id,
        role_id,
        &permissions,
    )
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        None,
        Some(principal.user_id),
        "role.permissions.updated",
        "role",
        Some(role_id.to_string()),
        serde_json::json!({"permission_count": permissions.len()}),
    )
    .await
    .map_err(database_error)?;
    let role = fetch_role(&mut transaction, principal.organization_id, role_id)
        .await
        .map_err(database_error)?
        .ok_or(ApiError::NotFound)?;
    transaction.commit().await.map_err(database_error)?;

    Ok(Json(role))
}

pub async fn set_organization_roles(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(user_id): Path<Uuid>,
    Json(request): Json<SetOrganizationRolesRequest>,
) -> Result<axum::http::StatusCode, ApiError> {
    require_organization_permission(state.pool(), &principal, "organization.roles.manage").await?;
    let requested_role_count = request.role_ids.len();
    let mut role_ids = request.role_ids;
    role_ids.sort_unstable();
    role_ids.dedup();
    if role_ids.len() != requested_role_count {
        return Err(ApiError::Validation("Role identifiers must be unique."));
    }

    let membership_exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM organization_memberships \
         WHERE organization_id = $1 AND user_id = $2 AND status = 'active' \
           AND (valid_until IS NULL OR valid_until > now()))",
    )
    .bind(principal.organization_id)
    .bind(user_id)
    .fetch_one(state.pool())
    .await
    .map_err(database_error)?;
    if !membership_exists {
        return Err(ApiError::NotFound);
    }

    let role_count = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM roles WHERE organization_id = $1 AND id = ANY($2)",
    )
    .bind(principal.organization_id)
    .bind(&role_ids)
    .fetch_one(state.pool())
    .await
    .map_err(database_error)?;
    if role_count != role_ids.len() as i64 {
        return Err(ApiError::Validation("One or more roles are invalid."));
    }

    let target_has_admin = user_has_permission(
        state.pool(),
        principal.organization_id,
        user_id,
        "organization.users.manage",
    )
    .await?;
    if target_has_admin {
        let other_admin_exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM organization_role_assignments ora \
             JOIN role_permissions rp ON rp.organization_id = ora.organization_id AND rp.role_id = ora.role_id \
             JOIN users u ON u.id = ora.user_id \
             WHERE ora.organization_id = $1 AND ora.user_id <> $2 AND ora.revoked_at IS NULL \
               AND u.status = 'active' AND rp.permission_code = 'organization.users.manage')",
        )
        .bind(principal.organization_id)
        .bind(user_id)
        .fetch_one(state.pool())
        .await
        .map_err(database_error)?;
        let new_roles_keep_admin = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM role_permissions rp \
             WHERE rp.organization_id = $1 AND rp.role_id = ANY($2) \
               AND rp.permission_code = 'organization.users.manage')",
        )
        .bind(principal.organization_id)
        .bind(&role_ids)
        .fetch_one(state.pool())
        .await
        .map_err(database_error)?;
        if !other_admin_exists && !new_roles_keep_admin {
            return Err(ApiError::Conflict);
        }
    }

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query(
        "UPDATE organization_role_assignments SET revoked_at = now(), revoked_by = $3 \
         WHERE organization_id = $1 AND user_id = $2 AND revoked_at IS NULL",
    )
    .bind(principal.organization_id)
    .bind(user_id)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    for role_id in &role_ids {
        sqlx::query(
            "INSERT INTO organization_role_assignments (organization_id, user_id, role_id, granted_by) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(principal.organization_id)
        .bind(user_id)
        .bind(role_id)
        .bind(principal.user_id)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    }
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        None,
        Some(principal.user_id),
        "organization.member.roles.updated",
        "user",
        Some(user_id.to_string()),
        serde_json::json!({"role_ids": role_ids}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    Ok(axum::http::StatusCode::NO_CONTENT)
}

fn normalize_permissions(mut permissions: Vec<String>) -> Result<Vec<String>, ApiError> {
    if permissions
        .iter()
        .any(|permission| permission.trim() != permission)
    {
        return Err(ApiError::Validation(
            "Permission codes must not contain surrounding whitespace.",
        ));
    }
    permissions.sort();
    permissions.dedup();
    if permissions.len() > 100 {
        return Err(ApiError::Validation("Too many permissions were supplied."));
    }
    Ok(permissions)
}

async fn validate_permissions(pool: &PgPool, permissions: &[String]) -> Result<(), ApiError> {
    let count =
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM permissions WHERE code = ANY($1)")
            .bind(permissions)
            .fetch_one(pool)
            .await
            .map_err(database_error)?;
    if count != permissions.len() as i64 {
        return Err(ApiError::Validation(
            "One or more permission codes are invalid.",
        ));
    }
    Ok(())
}

async fn insert_role_permissions(
    transaction: &mut Transaction<'_, Postgres>,
    organization_id: Uuid,
    role_id: Uuid,
    permissions: &[String],
) -> Result<(), sqlx::Error> {
    for permission in permissions {
        sqlx::query(
            "INSERT INTO role_permissions (organization_id, role_id, permission_code) \
             VALUES ($1, $2, $3)",
        )
        .bind(organization_id)
        .bind(role_id)
        .bind(permission)
        .execute(&mut **transaction)
        .await?;
    }
    Ok(())
}

async fn fetch_role(
    transaction: &mut Transaction<'_, Postgres>,
    organization_id: Uuid,
    role_id: Uuid,
) -> Result<Option<RoleResponse>, sqlx::Error> {
    sqlx::query_as::<_, RoleResponse>(
        "SELECT r.id, r.code, r.name, r.is_system, \
           COALESCE(array_agg(rp.permission_code ORDER BY rp.permission_code) \
             FILTER (WHERE rp.permission_code IS NOT NULL), ARRAY[]::TEXT[]) AS permissions \
         FROM roles r LEFT JOIN role_permissions rp \
           ON rp.organization_id = r.organization_id AND rp.role_id = r.id \
         WHERE r.organization_id = $1 AND r.id = $2 GROUP BY r.id",
    )
    .bind(organization_id)
    .bind(role_id)
    .fetch_optional(&mut **transaction)
    .await
}

async fn user_has_permission(
    pool: &PgPool,
    organization_id: Uuid,
    user_id: Uuid,
    permission: &str,
) -> Result<bool, ApiError> {
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM organization_role_assignments ora \
         JOIN role_permissions rp ON rp.organization_id = ora.organization_id AND rp.role_id = ora.role_id \
         WHERE ora.organization_id = $1 AND ora.user_id = $2 AND ora.revoked_at IS NULL \
           AND rp.permission_code = $3)",
    )
    .bind(organization_id)
    .bind(user_id)
    .bind(permission)
    .fetch_one(pool)
    .await
    .map_err(database_error)
}

pub async fn list_company_members(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<CompanyMemberResponse>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.members.manage",
    )
    .await?;
    let members = sqlx::query_as::<_, CompanyMemberResponse>(
        "SELECT u.id AS user_id, u.email, u.display_name, \
           array_agg(cra.role_id ORDER BY cra.role_id) AS role_ids \
         FROM company_role_assignments cra \
         JOIN users u ON u.id = cra.user_id \
         WHERE cra.organization_id = $1 AND cra.company_id = $2 AND u.status = 'active' \
           AND cra.valid_from <= now() AND (cra.valid_until IS NULL OR cra.valid_until > now()) \
         GROUP BY u.id, u.email, u.display_name ORDER BY u.email",
    )
    .bind(principal.organization_id)
    .bind(company_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;

    Ok(Json(members))
}

pub async fn add_company_member(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(request): Json<AddCompanyMemberRequest>,
) -> Result<axum::http::StatusCode, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.members.manage",
    )
    .await?;
    require_company_permission(state.pool(), &principal, company_id, "company.roles.manage")
        .await?;
    replace_company_roles(
        state.pool(),
        &principal,
        company_id,
        request.user_id,
        request.role_ids,
    )
    .await?;

    Ok(axum::http::StatusCode::CREATED)
}

pub async fn set_company_roles(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, user_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<SetCompanyRolesRequest>,
) -> Result<axum::http::StatusCode, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.members.manage",
    )
    .await?;
    require_company_permission(state.pool(), &principal, company_id, "company.roles.manage")
        .await?;
    replace_company_roles(
        state.pool(),
        &principal,
        company_id,
        user_id,
        request.role_ids,
    )
    .await?;

    Ok(axum::http::StatusCode::NO_CONTENT)
}

async fn replace_company_roles(
    pool: &PgPool,
    principal: &AuthPrincipal,
    company_id: Uuid,
    user_id: Uuid,
    requested_role_ids: Vec<Uuid>,
) -> Result<(), ApiError> {
    let mut role_ids = requested_role_ids;
    let requested_count = role_ids.len();
    role_ids.sort_unstable();
    role_ids.dedup();
    if role_ids.len() != requested_count {
        return Err(ApiError::Validation("Role identifiers must be unique."));
    }

    let user_is_member = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM organization_memberships m \
         JOIN users u ON u.id = m.user_id \
         WHERE m.organization_id = $1 AND m.user_id = $2 AND m.status = 'active' \
           AND u.status = 'active' AND (m.valid_until IS NULL OR m.valid_until > now()))",
    )
    .bind(principal.organization_id)
    .bind(user_id)
    .fetch_one(pool)
    .await
    .map_err(database_error)?;
    if !user_is_member {
        return Err(ApiError::NotFound);
    }

    let role_count = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM roles WHERE organization_id = $1 AND id = ANY($2)",
    )
    .bind(principal.organization_id)
    .bind(&role_ids)
    .fetch_one(pool)
    .await
    .map_err(database_error)?;
    if role_count != role_ids.len() as i64 {
        return Err(ApiError::Validation("One or more roles are invalid."));
    }

    let target_is_admin = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM company_role_assignments cra \
         JOIN role_permissions rp ON rp.organization_id = cra.organization_id AND rp.role_id = cra.role_id \
         WHERE cra.organization_id = $1 AND cra.company_id = $2 AND cra.user_id = $3 \
           AND cra.valid_from <= now() AND (cra.valid_until IS NULL OR cra.valid_until > now()) \
           AND rp.permission_code = 'company.members.manage')",
    )
    .bind(principal.organization_id)
    .bind(company_id)
    .bind(user_id)
    .fetch_one(pool)
    .await
    .map_err(database_error)?;
    if target_is_admin {
        let other_admin_exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS ( \
             SELECT 1 FROM organization_role_assignments ora \
             JOIN role_permissions rp ON rp.organization_id = ora.organization_id AND rp.role_id = ora.role_id \
             JOIN users u ON u.id = ora.user_id \
             WHERE ora.organization_id = $1 AND ora.user_id <> $3 AND ora.revoked_at IS NULL \
               AND u.status = 'active' AND rp.permission_code = 'company.members.manage' \
             UNION ALL \
             SELECT 1 FROM company_role_assignments cra \
             JOIN role_permissions rp ON rp.organization_id = cra.organization_id AND rp.role_id = cra.role_id \
             JOIN users u ON u.id = cra.user_id \
             WHERE cra.organization_id = $1 AND cra.company_id = $2 AND cra.user_id <> $3 \
               AND cra.valid_from <= now() AND (cra.valid_until IS NULL OR cra.valid_until > now()) \
               AND u.status = 'active' AND rp.permission_code = 'company.members.manage' \
             )",
        )
        .bind(principal.organization_id)
        .bind(company_id)
        .bind(user_id)
        .fetch_one(pool)
        .await
        .map_err(database_error)?;
        let new_roles_keep_admin = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM role_permissions rp \
             WHERE rp.organization_id = $1 AND rp.role_id = ANY($2) \
               AND rp.permission_code = 'company.members.manage')",
        )
        .bind(principal.organization_id)
        .bind(&role_ids)
        .fetch_one(pool)
        .await
        .map_err(database_error)?;
        if !other_admin_exists && !new_roles_keep_admin {
            return Err(ApiError::Conflict);
        }
    }

    let mut transaction = pool.begin().await.map_err(database_error)?;
    sqlx::query(
        "UPDATE company_role_assignments SET valid_until = now() \
         WHERE organization_id = $1 AND company_id = $2 AND user_id = $3 \
           AND valid_from <= now() AND (valid_until IS NULL OR valid_until > now())",
    )
    .bind(principal.organization_id)
    .bind(company_id)
    .bind(user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    for role_id in &role_ids {
        sqlx::query(
            "INSERT INTO company_role_assignments \
             (organization_id, company_id, user_id, role_id, granted_by) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(principal.organization_id)
        .bind(company_id)
        .bind(user_id)
        .bind(role_id)
        .bind(principal.user_id)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    }
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "company.member.roles.updated",
        "user",
        Some(user_id.to_string()),
        serde_json::json!({"role_ids": role_ids}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok(())
}
