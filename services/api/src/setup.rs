use accounting_domain::{DateRange, validate_period};
use axum::{
    Json, Router,
    extract::{Extension, Path, State},
    routing::{get, post},
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    ApiState,
    auth::AuthPrincipal,
    error::ApiError,
    platform::{database_error, require_company_permission, write_audit_event},
};

#[derive(Debug, Deserialize)]
pub struct CurrencyInput {
    pub currency_code: String,
    pub name: String,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct SetCurrenciesRequest {
    pub functional_currency_code: String,
    pub currencies: Vec<CurrencyInput>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct CurrencyResponse {
    pub currency_code: String,
    pub name: String,
    pub enabled: bool,
    pub is_functional: bool,
}

#[derive(Debug, Deserialize)]
pub struct FiscalYearInput {
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
}

#[derive(Debug, Serialize, FromRow)]
pub struct FiscalYearResponse {
    pub id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub status: String,
}

#[derive(Debug, Deserialize)]
pub struct PeriodInput {
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
}

#[derive(Debug, Deserialize)]
pub struct PeriodReason {
    pub reason: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct PeriodResponse {
    pub id: Uuid,
    pub fiscal_year_id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub status: String,
    pub closed_by: Option<Uuid>,
    pub closed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub close_reason: Option<String>,
}

pub fn routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/api/v1/companies/{company_id}/currencies",
            get(list_currencies).put(set_currencies),
        )
        .route(
            "/api/v1/companies/{company_id}/fiscal-years",
            get(list_fiscal_years).post(create_fiscal_year),
        )
        .route(
            "/api/v1/companies/{company_id}/fiscal-years/{year_id}/periods",
            get(list_periods).post(create_period),
        )
        .route(
            "/api/v1/companies/{company_id}/periods/{period_id}/close",
            post(close_period),
        )
        .route(
            "/api/v1/companies/{company_id}/periods/{period_id}/reopen",
            post(reopen_period),
        )
}

pub async fn list_currencies(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<CurrencyResponse>>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.view").await?;
    let currencies = sqlx::query_as::<_, CurrencyResponse>(
        "SELECT cc.currency_code::text AS currency_code, cc.name, cc.enabled, \
           (cc.currency_code = c.functional_currency_code) AS is_functional \
         FROM company_currencies cc JOIN companies c ON c.id = cc.company_id \
         WHERE c.organization_id = $1 AND c.id = $2 ORDER BY cc.currency_code",
    )
    .bind(principal.organization_id)
    .bind(company_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;

    Ok(Json(currencies))
}

pub async fn set_currencies(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(request): Json<SetCurrenciesRequest>,
) -> Result<Json<Vec<CurrencyResponse>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.currencies.manage",
    )
    .await?;
    if request.currencies.is_empty() || request.currencies.len() > 100 {
        return Err(ApiError::Validation(
            "Between 1 and 100 currencies are required.",
        ));
    }

    let functional_code = request.functional_currency_code.trim().to_ascii_uppercase();
    let mut currencies = request.currencies;
    for currency in &mut currencies {
        currency.currency_code = currency.currency_code.trim().to_ascii_uppercase();
        currency.name = currency.name.trim().to_owned();
        if currency.currency_code.len() != 3
            || !currency
                .currency_code
                .chars()
                .all(|character| character.is_ascii_uppercase())
            || currency.name.is_empty()
            || currency.name.len() > 100
        {
            return Err(ApiError::Validation("Currency code or name is invalid."));
        }
    }
    currencies.sort_by(|left, right| left.currency_code.cmp(&right.currency_code));
    if currencies
        .windows(2)
        .any(|pair| pair[0].currency_code == pair[1].currency_code)
    {
        return Err(ApiError::Validation("Currency codes must be unique."));
    }
    if !currencies
        .iter()
        .any(|currency| currency.currency_code == functional_code && currency.enabled)
    {
        return Err(ApiError::Validation(
            "The functional currency must be enabled.",
        ));
    }

    let codes = currencies
        .iter()
        .map(|currency| currency.currency_code.clone())
        .collect::<Vec<_>>();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    lock_company(&mut transaction, principal.organization_id, company_id).await?;
    sqlx::query("UPDATE companies SET functional_currency_code = NULL WHERE id = $1")
        .bind(company_id)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    sqlx::query(
        "UPDATE company_currencies SET enabled = FALSE WHERE company_id = $1 \
         AND NOT (currency_code::text = ANY($2))",
    )
    .bind(company_id)
    .bind(&codes)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    for currency in &currencies {
        sqlx::query(
            "INSERT INTO company_currencies (company_id, currency_code, name, enabled) \
             VALUES ($1, $2, $3, $4) \
             ON CONFLICT (company_id, currency_code) DO UPDATE SET \
               name = EXCLUDED.name, enabled = EXCLUDED.enabled",
        )
        .bind(company_id)
        .bind(&currency.currency_code)
        .bind(&currency.name)
        .bind(currency.enabled)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    }
    sqlx::query(
        "UPDATE companies SET functional_currency_code = $2, updated_at = now() WHERE id = $1",
    )
    .bind(company_id)
    .bind(&functional_code)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "company.currencies.updated",
        "company_currency",
        Some(company_id.to_string()),
        serde_json::json!({"currency_codes": codes, "functional_currency_code": functional_code}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    list_currency_records(state.pool(), principal.organization_id, company_id)
        .await
        .map(Json)
}

async fn list_currency_records(
    pool: &PgPool,
    organization_id: Uuid,
    company_id: Uuid,
) -> Result<Vec<CurrencyResponse>, ApiError> {
    sqlx::query_as::<_, CurrencyResponse>(
        "SELECT cc.currency_code::text AS currency_code, cc.name, cc.enabled, \
           (cc.currency_code = c.functional_currency_code) AS is_functional \
         FROM company_currencies cc JOIN companies c ON c.id = cc.company_id \
         WHERE c.organization_id = $1 AND c.id = $2 ORDER BY cc.currency_code",
    )
    .bind(organization_id)
    .bind(company_id)
    .fetch_all(pool)
    .await
    .map_err(database_error)
}

pub async fn list_fiscal_years(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<FiscalYearResponse>>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.view").await?;
    let years = sqlx::query_as::<_, FiscalYearResponse>(
        "SELECT id, name, start_date, end_date, status FROM fiscal_years \
         WHERE company_id = $1 ORDER BY start_date",
    )
    .bind(company_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;

    Ok(Json(years))
}

pub async fn create_fiscal_year(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(request): Json<FiscalYearInput>,
) -> Result<(axum::http::StatusCode, Json<FiscalYearResponse>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.fiscal_years.manage",
    )
    .await?;
    let name = request.name.trim();
    if name.is_empty() || name.len() > 100 {
        return Err(ApiError::Validation(
            "Fiscal year name is required and limited to 100 bytes.",
        ));
    }
    let range = DateRange::new(request.start_date, request.end_date)
        .map_err(|_| ApiError::Validation("Fiscal year dates are invalid."))?;

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    lock_company(&mut transaction, principal.organization_id, company_id).await?;
    let overlaps = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM fiscal_years WHERE company_id = $1 \
         AND start_date <= $3 AND end_date >= $2)",
    )
    .bind(company_id)
    .bind(range.start)
    .bind(range.end)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    if overlaps {
        return Err(ApiError::Conflict);
    }

    let year_id = Uuid::new_v4();
    let year = sqlx::query_as::<_, FiscalYearResponse>(
        "INSERT INTO fiscal_years (id, company_id, name, start_date, end_date) \
         VALUES ($1, $2, $3, $4, $5) \
         RETURNING id, name, start_date, end_date, status",
    )
    .bind(year_id)
    .bind(company_id)
    .bind(name)
    .bind(range.start)
    .bind(range.end)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "fiscal_year.created",
        "fiscal_year",
        Some(year_id.to_string()),
        serde_json::json!({"start_date": range.start, "end_date": range.end}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    Ok((axum::http::StatusCode::CREATED, Json(year)))
}

pub async fn list_periods(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, year_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Vec<PeriodResponse>>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.view").await?;
    let periods = sqlx::query_as::<_, PeriodResponse>(
        "SELECT p.id, p.fiscal_year_id, p.name, p.start_date, p.end_date, p.status, \
                p.closed_by, p.closed_at, p.close_reason \
         FROM accounting_periods p JOIN fiscal_years fy \
           ON fy.company_id = p.company_id AND fy.id = p.fiscal_year_id \
         WHERE p.company_id = $1 AND p.fiscal_year_id = $2 ORDER BY p.start_date",
    )
    .bind(company_id)
    .bind(year_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;

    Ok(Json(periods))
}

pub async fn create_period(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, year_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<PeriodInput>,
) -> Result<(axum::http::StatusCode, Json<PeriodResponse>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.periods.manage",
    )
    .await?;
    let name = request.name.trim();
    if name.is_empty() || name.len() > 100 {
        return Err(ApiError::Validation(
            "Period name is required and limited to 100 bytes.",
        ));
    }
    let period_range = DateRange::new(request.start_date, request.end_date)
        .map_err(|_| ApiError::Validation("Period dates are invalid."))?;

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let year = sqlx::query_as::<_, FiscalYearResponse>(
        "SELECT id, name, start_date, end_date, status FROM fiscal_years \
         WHERE company_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(company_id)
    .bind(year_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if year.status != "open" {
        return Err(ApiError::Conflict);
    }
    let year_range =
        DateRange::new(year.start_date, year.end_date).map_err(|_| ApiError::Internal)?;
    let existing = sqlx::query_as::<_, (NaiveDate, NaiveDate)>(
        "SELECT start_date, end_date FROM accounting_periods WHERE company_id = $1 AND fiscal_year_id = $2",
    )
    .bind(company_id)
    .bind(year_id)
    .fetch_all(&mut *transaction)
    .await
    .map_err(database_error)?
    .into_iter()
    .map(|(start, end)| DateRange { start, end })
    .collect::<Vec<_>>();
    validate_period(year_range, period_range, &existing).map_err(|_| ApiError::Conflict)?;

    let period_id = Uuid::new_v4();
    let period = sqlx::query_as::<_, PeriodResponse>(
        "INSERT INTO accounting_periods (id, company_id, fiscal_year_id, name, start_date, end_date) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         RETURNING id, fiscal_year_id, name, start_date, end_date, status, closed_by, closed_at, close_reason",
    )
    .bind(period_id)
    .bind(company_id)
    .bind(year_id)
    .bind(name)
    .bind(period_range.start)
    .bind(period_range.end)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "accounting_period.created",
        "accounting_period",
        Some(period_id.to_string()),
        serde_json::json!({"fiscal_year_id": year_id, "start_date": period_range.start, "end_date": period_range.end}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    Ok((axum::http::StatusCode::CREATED, Json(period)))
}

async fn lock_company(
    transaction: &mut Transaction<'_, Postgres>,
    organization_id: Uuid,
    company_id: Uuid,
) -> Result<(), ApiError> {
    let company = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM companies WHERE organization_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(organization_id)
    .bind(company_id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)?;
    company.map(|_| ()).ok_or(ApiError::NotFound)
}

pub async fn close_period(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, period_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<PeriodReason>,
) -> Result<Json<PeriodResponse>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.periods.close",
    )
    .await?;
    let reason = validate_reason(&request.reason)?;
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    lock_period(
        &mut transaction,
        principal.organization_id,
        company_id,
        period_id,
    )
    .await?;
    let period = sqlx::query_as::<_, PeriodResponse>(
        "UPDATE accounting_periods SET status = 'closed', closed_by = $3, \
             closed_at = now(), close_reason = $4 \
         WHERE company_id = $1 AND id = $2 AND status = 'open' \
         RETURNING id, fiscal_year_id, name, start_date, end_date, status, closed_by, closed_at, close_reason",
    )
    .bind(company_id)
    .bind(period_id)
    .bind(principal.user_id)
    .bind(reason)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::Conflict)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "accounting_period.closed",
        "accounting_period",
        Some(period_id.to_string()),
        serde_json::json!({"reason": reason}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    Ok(Json(period))
}

pub async fn reopen_period(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, period_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<PeriodReason>,
) -> Result<Json<PeriodResponse>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.periods.reopen",
    )
    .await?;
    let reason = validate_reason(&request.reason)?;
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    lock_period(
        &mut transaction,
        principal.organization_id,
        company_id,
        period_id,
    )
    .await?;
    let period = sqlx::query_as::<_, PeriodResponse>(
        "UPDATE accounting_periods SET status = 'open', closed_by = NULL, \
             closed_at = NULL, close_reason = NULL \
         WHERE company_id = $1 AND id = $2 AND status = 'closed' \
         RETURNING id, fiscal_year_id, name, start_date, end_date, status, closed_by, closed_at, close_reason",
    )
    .bind(company_id)
    .bind(period_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::Conflict)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "accounting_period.reopened",
        "accounting_period",
        Some(period_id.to_string()),
        serde_json::json!({"reason": reason}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    Ok(Json(period))
}

async fn lock_period(
    transaction: &mut Transaction<'_, Postgres>,
    organization_id: Uuid,
    company_id: Uuid,
    period_id: Uuid,
) -> Result<(), ApiError> {
    let period = sqlx::query_scalar::<_, Uuid>(
        "SELECT p.id FROM accounting_periods p \
         JOIN companies c ON c.id = p.company_id \
         WHERE c.organization_id = $1 AND p.company_id = $2 AND p.id = $3 \
         FOR UPDATE OF p",
    )
    .bind(organization_id)
    .bind(company_id)
    .bind(period_id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)?;
    period.map(|_| ()).ok_or(ApiError::NotFound)
}

fn validate_reason(reason: &str) -> Result<&str, ApiError> {
    let reason = reason.trim();
    if reason.len() < 3 || reason.len() > 500 {
        return Err(ApiError::Validation(
            "A reason between 3 and 500 bytes is required.",
        ));
    }
    Ok(reason)
}
