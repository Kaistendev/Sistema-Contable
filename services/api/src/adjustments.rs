use std::collections::HashSet;

use axum::{
    Json, Router,
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    ApiState,
    auth::AuthPrincipal,
    error::ApiError,
    platform::{database_error, require_company_permission, write_audit_event},
};

const MAX_DECIMAL_SCALE: u32 = 8;

pub fn routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/api/v1/companies/{company_id}/adjustment-methodologies",
            get(list_methodologies).post(create_methodology),
        )
        .route(
            "/api/v1/companies/{company_id}/adjustment-methodologies/{methodology_id}/approve",
            post(approve_methodology),
        )
        .route(
            "/api/v1/companies/{company_id}/adjustment-indices",
            get(list_indices).post(create_index),
        )
        .route(
            "/api/v1/companies/{company_id}/adjustment-indices/{index_id}/approve",
            post(approve_index),
        )
        .route(
            "/api/v1/companies/{company_id}/fiscal-adjustment-runs",
            get(list_fiscal_runs).post(create_fiscal_run),
        )
        .route(
            "/api/v1/companies/{company_id}/fiscal-adjustment-runs/{run_id}",
            get(get_fiscal_run),
        )
        .route(
            "/api/v1/companies/{company_id}/fiscal-adjustment-runs/{run_id}/review",
            post(review_fiscal_run),
        )
        .route(
            "/api/v1/companies/{company_id}/financial-reexpression-runs",
            get(list_reexpression_runs).post(create_reexpression_run),
        )
        .route(
            "/api/v1/companies/{company_id}/financial-reexpression-runs/{run_id}",
            get(get_reexpression_run),
        )
        .route(
            "/api/v1/companies/{company_id}/financial-reexpression-runs/{run_id}/review",
            post(review_reexpression_run),
        )
}

#[derive(Debug, FromRow)]
struct MethodologyRow {
    id: Uuid,
    adjustment_type: String,
    code: String,
    version: String,
    method: String,
    source: String,
    effective_from: NaiveDate,
    effective_to: Option<NaiveDate>,
    parameters: Value,
    status: String,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    approved_by: Option<Uuid>,
    approved_at: Option<DateTime<Utc>>,
    review_reference: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
struct CreateMethodology {
    adjustment_type: String,
    code: String,
    version: String,
    method: String,
    source: String,
    effective_from: NaiveDate,
    effective_to: Option<NaiveDate>,
    parameters: Value,
}

#[derive(Debug, Deserialize)]
struct MethodologyFilter {
    adjustment_type: String,
}

#[derive(Debug, Deserialize)]
struct MethodologyApproval {
    adjustment_type: String,
    review_reference: String,
}

#[derive(Debug, FromRow)]
struct IndexRow {
    id: Uuid,
    index_code: String,
    index_date: NaiveDate,
    index_value: Decimal,
    source_reference: String,
    source_description: String,
    status: String,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    approved_by: Option<Uuid>,
    approved_at: Option<DateTime<Utc>>,
    review_reference: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CreateIndex {
    index_code: String,
    index_date: NaiveDate,
    index_value: String,
    source_reference: String,
    source_description: String,
}

#[derive(Debug, Deserialize)]
struct IndexFilter {
    index_code: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ReviewRequest {
    review_reference: String,
}

#[derive(Debug, FromRow)]
struct PeriodRow {
    id: Uuid,
    start_date: NaiveDate,
    end_date: NaiveDate,
    status: String,
}

#[derive(Debug, Deserialize, Serialize)]
struct CreateRun {
    period_id: Uuid,
    methodology_id: Uuid,
    idempotency_key: String,
    workpapers: Vec<CreateWorkpaper>,
}

#[derive(Debug, Deserialize, Serialize)]
struct CreateWorkpaper {
    journal_entry_line_id: Uuid,
    base_amount: String,
    base_index_date: NaiveDate,
    target_index_date: NaiveDate,
    source_reference: String,
}

#[derive(Debug, FromRow)]
struct RunRow {
    id: Uuid,
    adjustment_type: String,
    accounting_period_id: Uuid,
    methodology_id: Uuid,
    methodology_version: String,
    methodology_code: String,
    methodology_source: String,
    methodology_review_reference: String,
    methodology_effective_from: NaiveDate,
    methodology_effective_to: Option<NaiveDate>,
    method: String,
    index_code: String,
    period_start: NaiveDate,
    period_end: NaiveDate,
    total_adjustment: Decimal,
    generated_by: Uuid,
    generated_at: DateTime<Utc>,
    status: String,
    reviewed_by: Option<Uuid>,
    reviewed_at: Option<DateTime<Utc>>,
    review_reference: Option<String>,
}

#[derive(Debug, FromRow)]
struct WorkpaperRow {
    journal_entry_line_id: Uuid,
    journal_entry_id: Uuid,
    account_id: Uuid,
    index_code: String,
    base_index_date: NaiveDate,
    target_index_date: NaiveDate,
    base_amount: Decimal,
    base_index_value: Decimal,
    base_index_source_reference: String,
    base_index_review_reference: String,
    target_index_value: Decimal,
    target_index_source_reference: String,
    target_index_review_reference: String,
    indexed_amount: Decimal,
    adjustment_amount: Decimal,
    source_reference: String,
}

#[derive(Debug)]
struct CalculatedWorkpaper {
    journal_entry_line_id: Uuid,
    base_index_date: NaiveDate,
    target_index_date: NaiveDate,
    base_amount: Decimal,
    base_index_value: Decimal,
    base_index_source_reference: String,
    base_index_review_reference: String,
    target_index_value: Decimal,
    target_index_source_reference: String,
    target_index_review_reference: String,
    indexed_amount: Decimal,
    adjustment_amount: Decimal,
    source_reference: String,
}

#[derive(Debug, FromRow)]
struct ExistingRun {
    id: Uuid,
    adjustment_type: String,
    payload_hash: Vec<u8>,
}

#[derive(Debug, FromRow)]
struct ApprovedIndex {
    index_value: Decimal,
    source_reference: String,
    review_reference: String,
}

fn adjustment_type(value: &str) -> Result<&'static str, ApiError> {
    match value {
        "fiscal_adjustment" => Ok("fiscal_adjustment"),
        "financial_reexpression" => Ok("financial_reexpression"),
        _ => Err(ApiError::Validation("The adjustment type is invalid.")),
    }
}

fn validate_text(value: &str, max_length: usize) -> bool {
    let value = value.trim();
    !value.is_empty() && value.len() <= max_length
}

fn parse_amount(value: &str, allow_zero: bool) -> Result<Decimal, ApiError> {
    let amount = Decimal::from_str_exact(value)
        .map_err(|_| ApiError::Validation("A decimal amount is invalid."))?;
    if (!allow_zero && amount.is_zero()) || !supports_database_decimal(amount) {
        return Err(ApiError::Validation(
            "The decimal amount is outside supported bounds.",
        ));
    }
    Ok(amount)
}

fn decimal_string(value: Decimal) -> String {
    value.normalize().to_string()
}

fn supports_database_decimal(value: Decimal) -> bool {
    let value = value.normalize();
    value.scale() <= MAX_DECIMAL_SCALE && value.abs().trunc().to_string().len() <= 20
}

fn methodology_value(row: MethodologyRow) -> Value {
    json!({
        "id": row.id,
        "adjustment_type": row.adjustment_type,
        "code": row.code,
        "version": row.version,
        "method": row.method,
        "source": row.source,
        "effective_from": row.effective_from,
        "effective_to": row.effective_to,
        "parameters": row.parameters,
        "status": row.status,
        "created_by": row.created_by,
        "created_at": row.created_at,
        "approved_by": row.approved_by,
        "approved_at": row.approved_at,
        "review_reference": row.review_reference,
    })
}

fn index_value(row: IndexRow) -> Value {
    json!({
        "id": row.id,
        "index_code": row.index_code,
        "index_date": row.index_date,
        "index_value": decimal_string(row.index_value),
        "source_reference": row.source_reference,
        "source_description": row.source_description,
        "status": row.status,
        "created_by": row.created_by,
        "created_at": row.created_at,
        "approved_by": row.approved_by,
        "approved_at": row.approved_at,
        "review_reference": row.review_reference,
    })
}

fn validate_methodology(input: &CreateMethodology) -> Result<(), ApiError> {
    adjustment_type(&input.adjustment_type)?;
    if !validate_text(&input.code, 80)
        || !validate_text(&input.version, 50)
        || !validate_text(&input.source, 500)
        || input.method != "indexed_amount"
        || input
            .effective_to
            .is_some_and(|end| end < input.effective_from)
        || input.parameters.get("rounding").and_then(Value::as_str)
            != Some("exact_eight_decimal_places")
        || !input
            .parameters
            .get("index_code")
            .and_then(Value::as_str)
            .is_some_and(|code| validate_text(code, 80))
    {
        return Err(ApiError::Validation(
            "The adjustment methodology is invalid or unsupported.",
        ));
    }
    Ok(())
}

fn calculate_indexed_amount(
    base_amount: Decimal,
    base_index: Decimal,
    target_index: Decimal,
) -> Result<(Decimal, Decimal), ApiError> {
    if base_index <= Decimal::ZERO || target_index <= Decimal::ZERO {
        return Err(ApiError::Validation(
            "An adjustment index must be positive.",
        ));
    }
    let indexed_numerator = base_amount
        .checked_mul(target_index)
        .ok_or(ApiError::Validation(
            "The indexed amount exceeds supported bounds.",
        ))?;
    let indexed_amount = indexed_numerator
        .checked_div(base_index)
        .ok_or(ApiError::Validation(
            "The indexed amount cannot be calculated.",
        ))?;
    if !supports_database_decimal(indexed_amount)
        || indexed_amount.checked_mul(base_index) != Some(indexed_numerator)
    {
        return Err(ApiError::Validation(
            "The indexed amount cannot be represented exactly at eight decimal places.",
        ));
    }
    let adjustment_amount = indexed_amount
        .checked_sub(base_amount)
        .ok_or(ApiError::Validation(
            "The adjustment exceeds supported bounds.",
        ))?;
    if !supports_database_decimal(adjustment_amount) {
        return Err(ApiError::Validation(
            "The adjustment cannot be represented exactly at eight decimal places.",
        ));
    }
    Ok((indexed_amount, adjustment_amount))
}

async fn list_methodologies(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Query(filter): Query<MethodologyFilter>,
) -> Result<Json<Vec<Value>>, ApiError> {
    let adjustment_type = adjustment_type(&filter.adjustment_type)?;
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.adjustments.view",
    )
    .await?;
    let rows = sqlx::query_as::<_, MethodologyRow>(
        "SELECT id, adjustment_type, code, version, method, source, effective_from, effective_to, \
                parameters, status, created_by, created_at, approved_by, approved_at, review_reference \
         FROM adjustment_methodologies WHERE company_id = $1 AND adjustment_type = $2 \
         ORDER BY code, version DESC",
    )
    .bind(company_id)
    .bind(adjustment_type)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(methodology_value).collect()))
}

async fn create_methodology(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(input): Json<CreateMethodology>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.adjustments.manage",
    )
    .await?;
    validate_methodology(&input)?;
    let id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let row = sqlx::query_as::<_, MethodologyRow>(
        "INSERT INTO adjustment_methodologies \
         (id, company_id, adjustment_type, code, version, method, source, effective_from, effective_to, parameters, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
         RETURNING id, adjustment_type, code, version, method, source, effective_from, effective_to, parameters, status, \
                   created_by, created_at, approved_by, approved_at, review_reference",
    )
    .bind(id)
    .bind(company_id)
    .bind(&input.adjustment_type)
    .bind(input.code.trim())
    .bind(input.version.trim())
    .bind(&input.method)
    .bind(input.source.trim())
    .bind(input.effective_from)
    .bind(input.effective_to)
    .bind(&input.parameters)
    .bind(principal.user_id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "adjustment_methodology.created",
        "adjustment_methodology",
        Some(id.to_string()),
        json!({"adjustment_type": input.adjustment_type, "code": input.code, "version": input.version}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(methodology_value(row))))
}

async fn approve_methodology(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, methodology_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<MethodologyApproval>,
) -> Result<Json<Value>, ApiError> {
    let adjustment_type = adjustment_type(&input.adjustment_type)?;
    if !validate_text(&input.review_reference, 200) {
        return Err(ApiError::Validation(
            "A methodology review reference is required.",
        ));
    }
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.adjustments.approve",
    )
    .await?;
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let row = sqlx::query_as::<_, MethodologyRow>(
        "UPDATE adjustment_methodologies SET status = 'approved', approved_by = $4, approved_at = now(), review_reference = $5 \
         WHERE company_id = $1 AND id = $2 AND adjustment_type = $3 AND status = 'draft' \
         RETURNING id, adjustment_type, code, version, method, source, effective_from, effective_to, parameters, status, \
                   created_by, created_at, approved_by, approved_at, review_reference",
    )
    .bind(company_id)
    .bind(methodology_id)
    .bind(adjustment_type)
    .bind(principal.user_id)
    .bind(input.review_reference.trim())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?;
    let Some(row) = row else {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM adjustment_methodologies WHERE company_id = $1 AND id = $2 AND adjustment_type = $3)",
        )
        .bind(company_id)
        .bind(methodology_id)
        .bind(adjustment_type)
        .fetch_one(&mut *transaction)
        .await
        .map_err(database_error)?;
        if exists {
            return Err(ApiError::Conflict);
        }
        return Err(ApiError::NotFound);
    };
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "adjustment_methodology.approved",
        "adjustment_methodology",
        Some(methodology_id.to_string()),
        json!({"adjustment_type": adjustment_type, "review_reference": input.review_reference}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok(Json(methodology_value(row)))
}

async fn list_indices(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Query(filter): Query<IndexFilter>,
) -> Result<Json<Vec<Value>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.adjustments.view",
    )
    .await?;
    if filter
        .index_code
        .as_ref()
        .is_some_and(|code| !validate_text(code, 80))
    {
        return Err(ApiError::Validation(
            "The adjustment index code is invalid.",
        ));
    }
    let rows = sqlx::query_as::<_, IndexRow>(
        "SELECT id, index_code, index_date, index_value, source_reference, source_description, status, \
                created_by, created_at, approved_by, approved_at, review_reference \
         FROM adjustment_indices WHERE company_id = $1 AND ($2::text IS NULL OR index_code = $2) \
         ORDER BY index_code, index_date",
    )
    .bind(company_id)
    .bind(filter.index_code.as_deref())
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(index_value).collect()))
}

async fn create_index(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(input): Json<CreateIndex>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.adjustments.manage",
    )
    .await?;
    if !validate_text(&input.index_code, 80)
        || !validate_text(&input.source_reference, 200)
        || !validate_text(&input.source_description, 500)
    {
        return Err(ApiError::Validation(
            "The adjustment index source is invalid.",
        ));
    }
    let index_amount = parse_amount(&input.index_value, false)?;
    if index_amount.is_sign_negative() {
        return Err(ApiError::Validation(
            "An adjustment index must be positive.",
        ));
    }
    let id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let row = sqlx::query_as::<_, IndexRow>(
        "INSERT INTO adjustment_indices \
         (id, company_id, index_code, index_date, index_value, source_reference, source_description, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         RETURNING id, index_code, index_date, index_value, source_reference, source_description, status, \
                   created_by, created_at, approved_by, approved_at, review_reference",
    )
    .bind(id)
    .bind(company_id)
    .bind(input.index_code.trim())
    .bind(input.index_date)
    .bind(index_amount)
    .bind(input.source_reference.trim())
    .bind(input.source_description.trim())
    .bind(principal.user_id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "adjustment_index.created",
        "adjustment_index",
        Some(id.to_string()),
        json!({"index_code": input.index_code, "index_date": input.index_date, "source_reference": input.source_reference}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(index_value(row))))
}

async fn approve_index(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, index_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<ReviewRequest>,
) -> Result<Json<Value>, ApiError> {
    if !validate_text(&input.review_reference, 200) {
        return Err(ApiError::Validation(
            "An index review reference is required.",
        ));
    }
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.adjustments.approve",
    )
    .await?;
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let row = sqlx::query_as::<_, IndexRow>(
        "UPDATE adjustment_indices SET status = 'approved', approved_by = $3, approved_at = now(), review_reference = $4 \
         WHERE company_id = $1 AND id = $2 AND status = 'draft' \
         RETURNING id, index_code, index_date, index_value, source_reference, source_description, status, \
                   created_by, created_at, approved_by, approved_at, review_reference",
    )
    .bind(company_id)
    .bind(index_id)
    .bind(principal.user_id)
    .bind(input.review_reference.trim())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?;
    let Some(row) = row else {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM adjustment_indices WHERE company_id = $1 AND id = $2)",
        )
        .bind(company_id)
        .bind(index_id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(database_error)?;
        if exists {
            return Err(ApiError::Conflict);
        }
        return Err(ApiError::NotFound);
    };
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "adjustment_index.approved",
        "adjustment_index",
        Some(index_id.to_string()),
        json!({"review_reference": input.review_reference}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok(Json(index_value(row)))
}

async fn create_fiscal_run(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(input): Json<CreateRun>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    create_run(state, principal, company_id, input, "fiscal_adjustment").await
}

async fn create_reexpression_run(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(input): Json<CreateRun>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    create_run(
        state,
        principal,
        company_id,
        input,
        "financial_reexpression",
    )
    .await
}

async fn create_run(
    state: ApiState,
    principal: AuthPrincipal,
    company_id: Uuid,
    input: CreateRun,
    requested_type: &'static str,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.adjustments.calculate",
    )
    .await?;
    validate_run_input(&input)?;
    let payload = serde_json::to_vec(&input).map_err(|_| ApiError::Internal)?;
    let payload_hash = Sha256::digest(payload).to_vec();
    if let Some(existing) =
        find_existing_run(state.pool(), company_id, &input.idempotency_key).await?
    {
        return return_existing_run(
            state.pool(),
            company_id,
            existing,
            requested_type,
            &payload_hash,
        )
        .await;
    }

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let methodology = sqlx::query_as::<_, MethodologyRow>(
        "SELECT id, adjustment_type, code, version, method, source, effective_from, effective_to, parameters, status, \
                created_by, created_at, approved_by, approved_at, review_reference \
         FROM adjustment_methodologies WHERE company_id = $1 AND id = $2 AND adjustment_type = $3",
    )
    .bind(company_id)
    .bind(input.methodology_id)
    .bind(requested_type)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if methodology.status != "approved" {
        return Err(ApiError::Conflict);
    }
    let methodology_review_reference = methodology
        .review_reference
        .clone()
        .ok_or(ApiError::Internal)?;
    let period = sqlx::query_as::<_, PeriodRow>(
        "SELECT id, start_date, end_date, status FROM accounting_periods WHERE company_id = $1 AND id = $2 FOR SHARE",
    )
    .bind(company_id)
    .bind(input.period_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if period.status != "closed" {
        return Err(ApiError::Conflict);
    }
    if methodology.method != "indexed_amount"
        || methodology
            .parameters
            .get("rounding")
            .and_then(Value::as_str)
            != Some("exact_eight_decimal_places")
        || methodology.effective_from > period.start_date
        || methodology
            .effective_to
            .is_some_and(|effective_to| effective_to < period.end_date)
    {
        return Err(ApiError::Validation(
            "The approved methodology does not cover this period or is unsupported.",
        ));
    }
    let index_code = methodology
        .parameters
        .get("index_code")
        .and_then(Value::as_str)
        .filter(|code| validate_text(code, 80))
        .ok_or(ApiError::Validation(
            "The approved methodology has no valid index series.",
        ))?
        .to_owned();

    let mut total_adjustment = Decimal::ZERO;
    let mut workpapers = Vec::with_capacity(input.workpapers.len());
    for workpaper in &input.workpapers {
        if workpaper.target_index_date != period.end_date
            || workpaper.base_index_date >= workpaper.target_index_date
            || !validate_text(&workpaper.source_reference, 200)
        {
            return Err(ApiError::Validation(
                "A workpaper must use approved indices through the period end and include a source reference.",
            ));
        }
        let base_amount = parse_amount(&workpaper.base_amount, true)?;
        let source_amount = sqlx::query_scalar::<_, Decimal>(
            "SELECT l.debit - l.credit FROM journal_entry_lines l \
             JOIN journal_entries e ON e.company_id = l.company_id AND e.id = l.journal_entry_id \
             WHERE l.company_id = $1 AND l.id = $2 AND e.accounting_period_id = $3 AND e.status = 'posted' \
             FOR SHARE OF e, l",
        )
        .bind(company_id)
        .bind(workpaper.journal_entry_line_id)
        .bind(period.id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(database_error)?
        .ok_or(ApiError::NotFound)?;
        if source_amount != base_amount {
            return Err(ApiError::Validation(
                "The workpaper amount must match its posted source journal line.",
            ));
        }
        let base_index = approved_index_value(
            &mut transaction,
            company_id,
            &index_code,
            workpaper.base_index_date,
        )
        .await?;
        let target_index = approved_index_value(
            &mut transaction,
            company_id,
            &index_code,
            workpaper.target_index_date,
        )
        .await?;
        let (indexed_amount, adjustment_amount) = calculate_indexed_amount(
            base_amount,
            base_index.index_value,
            target_index.index_value,
        )?;
        total_adjustment =
            total_adjustment
                .checked_add(adjustment_amount)
                .ok_or(ApiError::Validation(
                    "The total adjustment exceeds supported bounds.",
                ))?;
        if !supports_database_decimal(total_adjustment) {
            return Err(ApiError::Validation(
                "The total adjustment cannot be represented exactly at eight decimal places.",
            ));
        }
        workpapers.push(CalculatedWorkpaper {
            journal_entry_line_id: workpaper.journal_entry_line_id,
            base_index_date: workpaper.base_index_date,
            target_index_date: workpaper.target_index_date,
            base_amount,
            base_index_value: base_index.index_value,
            base_index_source_reference: base_index.source_reference,
            base_index_review_reference: base_index.review_reference,
            target_index_value: target_index.index_value,
            target_index_source_reference: target_index.source_reference,
            target_index_review_reference: target_index.review_reference,
            indexed_amount,
            adjustment_amount,
            source_reference: workpaper.source_reference.trim().to_owned(),
        });
    }

    let run_id = Uuid::new_v4();
    let inserted_id = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO adjustment_runs \
         (id, organization_id, company_id, adjustment_type, accounting_period_id, methodology_id, methodology_version, \
          methodology_code, methodology_source, methodology_review_reference, methodology_effective_from, methodology_effective_to, \
          method, index_code, period_start, period_end, idempotency_key, payload_hash, total_adjustment, generated_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20) \
         ON CONFLICT (company_id, idempotency_key) DO NOTHING RETURNING id",
    )
    .bind(run_id)
    .bind(principal.organization_id)
    .bind(company_id)
    .bind(requested_type)
    .bind(period.id)
    .bind(methodology.id)
    .bind(&methodology.version)
    .bind(&methodology.code)
    .bind(&methodology.source)
    .bind(&methodology_review_reference)
    .bind(methodology.effective_from)
    .bind(methodology.effective_to)
    .bind(&methodology.method)
    .bind(&index_code)
    .bind(period.start_date)
    .bind(period.end_date)
    .bind(&input.idempotency_key)
    .bind(&payload_hash)
    .bind(total_adjustment)
    .bind(principal.user_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?;
    if inserted_id.is_none() {
        transaction.rollback().await.map_err(database_error)?;
        let existing = find_existing_run(state.pool(), company_id, &input.idempotency_key)
            .await?
            .ok_or(ApiError::Internal)?;
        return return_existing_run(
            state.pool(),
            company_id,
            existing,
            requested_type,
            &payload_hash,
        )
        .await;
    }
    for workpaper in &workpapers {
        sqlx::query(
            "INSERT INTO adjustment_workpapers \
             (id, company_id, adjustment_run_id, journal_entry_line_id, index_code, base_index_date, target_index_date, \
              base_amount, base_index_value, base_index_source_reference, base_index_review_reference, target_index_value, \
              target_index_source_reference, target_index_review_reference, indexed_amount, adjustment_amount, source_reference) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)",
        )
        .bind(Uuid::new_v4())
        .bind(company_id)
        .bind(run_id)
        .bind(workpaper.journal_entry_line_id)
        .bind(&index_code)
        .bind(workpaper.base_index_date)
        .bind(workpaper.target_index_date)
        .bind(workpaper.base_amount)
        .bind(workpaper.base_index_value)
        .bind(&workpaper.base_index_source_reference)
        .bind(&workpaper.base_index_review_reference)
        .bind(workpaper.target_index_value)
        .bind(&workpaper.target_index_source_reference)
        .bind(&workpaper.target_index_review_reference)
        .bind(workpaper.indexed_amount)
        .bind(workpaper.adjustment_amount)
        .bind(&workpaper.source_reference)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    }
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "adjustment_run.generated",
        "adjustment_run",
        Some(run_id.to_string()),
        json!({"adjustment_type": requested_type, "period_id": period.id, "methodology_id": methodology.id, "workpaper_count": workpapers.len()}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    let response = get_run_value(state.pool(), company_id, run_id, requested_type)
        .await?
        .ok_or(ApiError::Internal)?;
    Ok((StatusCode::CREATED, Json(response)))
}

fn validate_run_input(input: &CreateRun) -> Result<(), ApiError> {
    if !validate_text(&input.idempotency_key, 100)
        || input.workpapers.is_empty()
        || input.workpapers.len() > 200
    {
        return Err(ApiError::Validation(
            "A run requires an idempotency key and between one and 200 workpapers.",
        ));
    }
    let mut source_lines = HashSet::with_capacity(input.workpapers.len());
    for workpaper in &input.workpapers {
        parse_amount(&workpaper.base_amount, true)?;
        if !source_lines.insert(workpaper.journal_entry_line_id) {
            return Err(ApiError::Validation(
                "A source journal line can appear only once in a run.",
            ));
        }
    }
    Ok(())
}

async fn approved_index_value(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    company_id: Uuid,
    index_code: &str,
    index_date: NaiveDate,
) -> Result<ApprovedIndex, ApiError> {
    let index = sqlx::query_as::<_, ApprovedIndex>(
        "SELECT index_value, source_reference, review_reference FROM adjustment_indices \
         WHERE company_id = $1 AND index_code = $2 AND index_date = $3 AND status = 'approved'",
    )
    .bind(company_id)
    .bind(index_code)
    .bind(index_date)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::Conflict)?;
    Ok(index)
}

async fn find_existing_run(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    idempotency_key: &str,
) -> Result<Option<ExistingRun>, ApiError> {
    sqlx::query_as::<_, ExistingRun>(
        "SELECT id, adjustment_type, payload_hash FROM adjustment_runs WHERE company_id = $1 AND idempotency_key = $2",
    )
    .bind(company_id)
    .bind(idempotency_key)
    .fetch_optional(pool)
    .await
    .map_err(database_error)
}

async fn return_existing_run(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    existing: ExistingRun,
    requested_type: &str,
    payload_hash: &[u8],
) -> Result<(StatusCode, Json<Value>), ApiError> {
    if existing.adjustment_type != requested_type || existing.payload_hash != payload_hash {
        return Err(ApiError::Conflict);
    }
    let response = get_run_value(pool, company_id, existing.id, requested_type)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok((StatusCode::OK, Json(response)))
}

async fn get_run_value(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    run_id: Uuid,
    requested_type: &str,
) -> Result<Option<Value>, ApiError> {
    let row = sqlx::query_as::<_, RunRow>(
        "SELECT id, adjustment_type, accounting_period_id, methodology_id, methodology_version, methodology_code, \
                methodology_source, methodology_review_reference, methodology_effective_from, methodology_effective_to, \
                method, index_code, \
                period_start, period_end, total_adjustment, generated_by, generated_at, status, reviewed_by, reviewed_at, review_reference \
         FROM adjustment_runs WHERE company_id = $1 AND id = $2 AND adjustment_type = $3",
    )
    .bind(company_id)
    .bind(run_id)
    .bind(requested_type)
    .fetch_optional(pool)
    .await
    .map_err(database_error)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let workpapers = sqlx::query_as::<_, WorkpaperRow>(
        "SELECT w.journal_entry_line_id, l.journal_entry_id, l.account_id, w.index_code, w.base_index_date, \
                w.target_index_date, w.base_amount, w.base_index_value, w.base_index_source_reference, \
                w.base_index_review_reference, w.target_index_value, w.target_index_source_reference, \
                w.target_index_review_reference, w.indexed_amount, w.adjustment_amount, w.source_reference \
         FROM adjustment_workpapers w \
         JOIN journal_entry_lines l ON l.company_id = w.company_id AND l.id = w.journal_entry_line_id \
         WHERE w.company_id = $1 AND w.adjustment_run_id = $2 ORDER BY w.journal_entry_line_id",
    )
    .bind(company_id)
    .bind(run_id)
    .fetch_all(pool)
    .await
    .map_err(database_error)?;
    Ok(Some(json!({
        "id": row.id,
        "adjustment_type": row.adjustment_type,
        "period_id": row.accounting_period_id,
        "period_start": row.period_start,
        "period_end": row.period_end,
        "methodology_id": row.methodology_id,
        "methodology_version": row.methodology_version,
        "methodology_code": row.methodology_code,
        "methodology_source": row.methodology_source,
        "methodology_review_reference": row.methodology_review_reference,
        "methodology_effective_from": row.methodology_effective_from,
        "methodology_effective_to": row.methodology_effective_to,
        "method": row.method,
        "index_code": row.index_code,
        "total_adjustment": decimal_string(row.total_adjustment),
        "generated_by": row.generated_by,
        "generated_at": row.generated_at,
        "status": row.status,
        "reviewed_by": row.reviewed_by,
        "reviewed_at": row.reviewed_at,
        "review_reference": row.review_reference,
        "workpapers": workpapers.into_iter().map(|paper| json!({
            "journal_entry_line_id": paper.journal_entry_line_id,
            "journal_entry_id": paper.journal_entry_id,
            "account_id": paper.account_id,
            "index_code": paper.index_code,
            "base_index_date": paper.base_index_date,
            "target_index_date": paper.target_index_date,
            "base_amount": decimal_string(paper.base_amount),
            "base_index_value": decimal_string(paper.base_index_value),
            "base_index_source_reference": paper.base_index_source_reference,
            "base_index_review_reference": paper.base_index_review_reference,
            "target_index_value": decimal_string(paper.target_index_value),
            "target_index_source_reference": paper.target_index_source_reference,
            "target_index_review_reference": paper.target_index_review_reference,
            "indexed_amount": decimal_string(paper.indexed_amount),
            "adjustment_amount": decimal_string(paper.adjustment_amount),
            "source_reference": paper.source_reference,
        })).collect::<Vec<_>>(),
    })))
}

async fn list_fiscal_runs(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<Value>>, ApiError> {
    list_runs(state, principal, company_id, "fiscal_adjustment").await
}

async fn list_reexpression_runs(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<Value>>, ApiError> {
    list_runs(state, principal, company_id, "financial_reexpression").await
}

async fn list_runs(
    state: ApiState,
    principal: AuthPrincipal,
    company_id: Uuid,
    requested_type: &'static str,
) -> Result<Json<Vec<Value>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.adjustments.view",
    )
    .await?;
    let run_ids = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM adjustment_runs WHERE company_id = $1 AND adjustment_type = $2 ORDER BY generated_at DESC, id",
    )
    .bind(company_id)
    .bind(requested_type)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    let mut runs = Vec::with_capacity(run_ids.len());
    for run_id in run_ids {
        if let Some(run) = get_run_value(state.pool(), company_id, run_id, requested_type).await? {
            runs.push(run);
        }
    }
    Ok(Json(runs))
}

async fn get_fiscal_run(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, run_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    get_run(state, principal, company_id, run_id, "fiscal_adjustment").await
}

async fn get_reexpression_run(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, run_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    get_run(
        state,
        principal,
        company_id,
        run_id,
        "financial_reexpression",
    )
    .await
}

async fn get_run(
    state: ApiState,
    principal: AuthPrincipal,
    company_id: Uuid,
    run_id: Uuid,
    requested_type: &'static str,
) -> Result<Json<Value>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.adjustments.view",
    )
    .await?;
    let run = get_run_value(state.pool(), company_id, run_id, requested_type)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(run))
}

async fn review_fiscal_run(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, run_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<ReviewRequest>,
) -> Result<Json<Value>, ApiError> {
    review_run(
        state,
        principal,
        company_id,
        run_id,
        input,
        "fiscal_adjustment",
    )
    .await
}

async fn review_reexpression_run(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, run_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<ReviewRequest>,
) -> Result<Json<Value>, ApiError> {
    review_run(
        state,
        principal,
        company_id,
        run_id,
        input,
        "financial_reexpression",
    )
    .await
}

async fn review_run(
    state: ApiState,
    principal: AuthPrincipal,
    company_id: Uuid,
    run_id: Uuid,
    input: ReviewRequest,
    requested_type: &'static str,
) -> Result<Json<Value>, ApiError> {
    if !validate_text(&input.review_reference, 200) {
        return Err(ApiError::Validation(
            "A professional review reference is required.",
        ));
    }
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.adjustments.approve",
    )
    .await?;
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let updated = sqlx::query_scalar::<_, Uuid>(
        "UPDATE adjustment_runs SET status = 'reviewed', reviewed_by = $4, reviewed_at = now(), review_reference = $5 \
         WHERE company_id = $1 AND id = $2 AND adjustment_type = $3 AND status = 'pending_review' RETURNING id",
    )
    .bind(company_id)
    .bind(run_id)
    .bind(requested_type)
    .bind(principal.user_id)
    .bind(input.review_reference.trim())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?;
    if updated.is_none() {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM adjustment_runs WHERE company_id = $1 AND id = $2 AND adjustment_type = $3)",
        )
        .bind(company_id)
        .bind(run_id)
        .bind(requested_type)
        .fetch_one(&mut *transaction)
        .await
        .map_err(database_error)?;
        if exists {
            return Err(ApiError::Conflict);
        }
        return Err(ApiError::NotFound);
    }
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "adjustment_run.reviewed",
        "adjustment_run",
        Some(run_id.to_string()),
        json!({"adjustment_type": requested_type, "review_reference": input.review_reference}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    let response = get_run_value(state.pool(), company_id, run_id, requested_type)
        .await?
        .ok_or(ApiError::Internal)?;
    Ok(Json(response))
}

#[cfg(test)]
mod tests {
    use super::{calculate_indexed_amount, parse_amount};
    use rust_decimal::Decimal;

    #[test]
    fn indexed_adjustment_uses_exact_decimal_arithmetic() {
        let (indexed, adjustment) = calculate_indexed_amount(
            Decimal::new(30, 2),
            Decimal::new(100, 0),
            Decimal::new(130, 0),
        )
        .unwrap();
        assert_eq!(indexed, Decimal::new(39, 2));
        assert_eq!(adjustment, Decimal::new(9, 2));
    }

    #[test]
    fn indexed_adjustment_rejects_unrepresentable_precision() {
        assert!(calculate_indexed_amount(Decimal::ONE, Decimal::new(3, 0), Decimal::ONE,).is_err());
        assert!(parse_amount("0.000000001", true).is_err());
        assert!(parse_amount("100000000000000000000", true).is_err());
    }
}
