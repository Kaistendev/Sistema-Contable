use accounting_domain::AccountCode;
use axum::{
    Json, Router,
    extract::{Extension, Path, State},
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    ApiState,
    auth::AuthPrincipal,
    error::ApiError,
    platform::{database_error, require_company_permission, write_audit_event},
};

#[derive(Debug, Deserialize)]
pub struct CreateAccountRequest {
    pub parent_account_id: Option<Uuid>,
    pub code: String,
    pub name: String,
    pub account_class: String,
    pub normal_balance: String,
    pub allows_posting: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAccountRequest {
    pub parent_account_id: Option<Option<Uuid>>,
    pub code: Option<String>,
    pub name: Option<String>,
    pub account_class: Option<String>,
    pub normal_balance: Option<String>,
    pub allows_posting: Option<bool>,
    pub status: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct AccountResponse {
    pub id: Uuid,
    pub parent_account_id: Option<Uuid>,
    pub code: String,
    pub name: String,
    pub account_class: String,
    pub normal_balance: String,
    pub allows_posting: bool,
    pub status: String,
}

pub fn routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/api/v1/companies/{company_id}/accounts",
            get(list_accounts).post(create_account),
        )
        .route(
            "/api/v1/companies/{company_id}/accounts/{account_id}",
            get(get_account).patch(update_account),
        )
}

pub async fn list_accounts(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<AccountResponse>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.accounts.view",
    )
    .await?;
    let accounts = sqlx::query_as::<_, AccountResponse>(
        "SELECT id, parent_account_id, code, name, account_class, normal_balance, allows_posting, status \
         FROM chart_accounts WHERE company_id = $1 ORDER BY code",
    )
    .bind(company_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;

    Ok(Json(accounts))
}

pub async fn create_account(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(request): Json<CreateAccountRequest>,
) -> Result<(axum::http::StatusCode, Json<AccountResponse>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.accounts.manage",
    )
    .await?;
    let code = validate_code(&request.code)?;
    let name = validate_text(&request.name, 200, "Account name is invalid.")?;
    let account_class = validate_text(&request.account_class, 50, "Account class is invalid.")?;
    validate_normal_balance(&request.normal_balance)?;
    if let Some(parent_id) = request.parent_account_id {
        require_group_parent(state.pool(), company_id, parent_id).await?;
    }

    let account_id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let account = sqlx::query_as::<_, AccountResponse>(
        "INSERT INTO chart_accounts (id, company_id, parent_account_id, code, name, account_class, normal_balance, allows_posting) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         RETURNING id, parent_account_id, code, name, account_class, normal_balance, allows_posting, status",
    )
    .bind(account_id)
    .bind(company_id)
    .bind(request.parent_account_id)
    .bind(code)
    .bind(name)
    .bind(account_class)
    .bind(&request.normal_balance)
    .bind(request.allows_posting)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "chart_account.created",
        "chart_account",
        Some(account_id.to_string()),
        serde_json::json!({"fields": ["code", "name", "parent_account_id", "account_class"]}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    Ok((axum::http::StatusCode::CREATED, Json(account)))
}

pub async fn get_account(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, account_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<AccountResponse>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.accounts.view",
    )
    .await?;
    let account = fetch_account(state.pool(), company_id, account_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(account))
}

pub async fn update_account(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, account_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<UpdateAccountRequest>,
) -> Result<Json<AccountResponse>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.accounts.manage",
    )
    .await?;
    let current = fetch_account(state.pool(), company_id, account_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if request
        .code
        .as_deref()
        .is_some_and(|code| validate_code(code).is_err())
        || request
            .name
            .as_deref()
            .is_some_and(|name| validate_text(name, 200, "").is_err())
        || request
            .account_class
            .as_deref()
            .is_some_and(|value| validate_text(value, 50, "").is_err())
        || request
            .normal_balance
            .as_deref()
            .is_some_and(|value| validate_normal_balance(value).is_err())
        || request
            .status
            .as_deref()
            .is_some_and(|status| !["active", "inactive"].contains(&status))
    {
        return Err(ApiError::Validation("Account fields are invalid."));
    }
    if request.code.is_none()
        && request.name.is_none()
        && request.account_class.is_none()
        && request.normal_balance.is_none()
        && request.allows_posting.is_none()
        && request.parent_account_id.is_none()
        && request.status.is_none()
    {
        return Err(ApiError::Validation(
            "At least one account field must be provided.",
        ));
    }

    let parent_account_id = request
        .parent_account_id
        .unwrap_or(current.parent_account_id);
    if let Some(parent_id) = parent_account_id {
        if parent_id == account_id {
            return Err(ApiError::Conflict);
        }
        require_group_parent(state.pool(), company_id, parent_id).await?;
        let creates_cycle = sqlx::query_scalar::<_, bool>(
            "WITH RECURSIVE descendants(id) AS ( \
               SELECT id FROM chart_accounts WHERE company_id = $1 AND parent_account_id = $2 \
               UNION ALL \
               SELECT child.id FROM chart_accounts child JOIN descendants d \
                 ON child.parent_account_id = d.id WHERE child.company_id = $1 \
             ) SELECT EXISTS (SELECT 1 FROM descendants WHERE id = $3)",
        )
        .bind(company_id)
        .bind(account_id)
        .bind(parent_id)
        .fetch_one(state.pool())
        .await
        .map_err(database_error)?;
        if creates_cycle {
            return Err(ApiError::Conflict);
        }
    }

    let allows_posting = request.allows_posting.unwrap_or(current.allows_posting);
    if allows_posting {
        let has_children = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM chart_accounts WHERE company_id = $1 AND parent_account_id = $2)",
        )
        .bind(company_id)
        .bind(account_id)
        .fetch_one(state.pool())
        .await
        .map_err(database_error)?;
        if has_children {
            return Err(ApiError::Conflict);
        }
    }

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let account = sqlx::query_as::<_, AccountResponse>(
        "UPDATE chart_accounts SET parent_account_id = $3, code = COALESCE($4, code), \
             name = COALESCE($5, name), account_class = COALESCE($6, account_class), \
             normal_balance = COALESCE($7, normal_balance), allows_posting = $8, \
             status = COALESCE($9, status), updated_at = now() \
         WHERE company_id = $1 AND id = $2 \
         RETURNING id, parent_account_id, code, name, account_class, normal_balance, allows_posting, status",
    )
    .bind(company_id)
    .bind(account_id)
    .bind(parent_account_id)
    .bind(request.code.as_deref().map(str::trim))
    .bind(request.name.as_deref().map(str::trim))
    .bind(request.account_class.as_deref().map(str::trim))
    .bind(request.normal_balance.as_deref())
    .bind(allows_posting)
    .bind(request.status.as_deref())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "chart_account.updated",
        "chart_account",
        Some(account_id.to_string()),
        serde_json::json!({
            "code_changed": request.code.is_some(),
            "name_changed": request.name.is_some(),
            "parent_changed": request.parent_account_id.is_some(),
            "status_changed": request.status.is_some()
        }),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    Ok(Json(account))
}

async fn fetch_account(
    pool: &PgPool,
    company_id: Uuid,
    account_id: Uuid,
) -> Result<Option<AccountResponse>, ApiError> {
    sqlx::query_as::<_, AccountResponse>(
        "SELECT id, parent_account_id, code, name, account_class, normal_balance, allows_posting, status \
         FROM chart_accounts WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(account_id)
    .fetch_optional(pool)
    .await
    .map_err(database_error)
}

async fn require_group_parent(
    pool: &PgPool,
    company_id: Uuid,
    parent_id: Uuid,
) -> Result<(), ApiError> {
    let allows_posting = sqlx::query_scalar::<_, bool>(
        "SELECT allows_posting FROM chart_accounts WHERE company_id = $1 AND id = $2 AND status = 'active'",
    )
    .bind(company_id)
    .bind(parent_id)
    .fetch_optional(pool)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if allows_posting {
        return Err(ApiError::Conflict);
    }
    Ok(())
}

fn validate_code(value: &str) -> Result<String, ApiError> {
    AccountCode::new(value.to_owned())
        .map(|code| code.as_str().to_owned())
        .map_err(|_| ApiError::Validation("Account code is invalid."))
}

fn validate_text<'a>(
    value: &'a str,
    maximum: usize,
    message: &'static str,
) -> Result<&'a str, ApiError> {
    let value = value.trim();
    if value.is_empty() || value.len() > maximum {
        return Err(ApiError::Validation(message));
    }
    Ok(value)
}

fn validate_normal_balance(value: &str) -> Result<(), ApiError> {
    if ["debit", "credit"].contains(&value) {
        Ok(())
    } else {
        Err(ApiError::Validation(
            "Normal balance must be debit or credit.",
        ))
    }
}
