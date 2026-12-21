use axum::{
    Json, Router,
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::Deserialize;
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
            "/api/v1/companies/{company_id}/business-methodologies",
            get(list_methodologies).post(create_methodology),
        )
        .route(
            "/api/v1/companies/{company_id}/business-methodologies/{methodology_id}/approve",
            post(approve_methodology),
        )
        .route(
            "/api/v1/companies/{company_id}/assets",
            get(list_assets).post(create_asset),
        )
        .route(
            "/api/v1/companies/{company_id}/assets/{asset_id}/depreciation-schedule",
            post(generate_depreciation_schedule),
        )
        .route(
            "/api/v1/companies/{company_id}/assets/{asset_id}/movements",
            get(list_asset_movements).post(create_asset_movement),
        )
        .route(
            "/api/v1/companies/{company_id}/employees",
            get(list_employees).post(create_employee),
        )
        .route(
            "/api/v1/companies/{company_id}/employees/{employee_id}/salary-history",
            get(list_salary_history).post(create_salary_history),
        )
        .route(
            "/api/v1/companies/{company_id}/employees/{employee_id}/labor-calculations",
            get(list_labor_calculations).post(create_labor_calculation),
        )
        .route(
            "/api/v1/companies/{company_id}/cost-structures",
            get(list_cost_structures).post(create_cost_structure),
        )
        .route(
            "/api/v1/companies/{company_id}/cost-structures/{structure_id}/runs",
            get(list_cost_runs).post(create_cost_run),
        )
}

#[derive(Debug, FromRow)]
struct MethodologyRow {
    id: Uuid,
    module: String,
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

#[derive(Debug, Deserialize)]
struct MethodologyInput {
    module: String,
    code: String,
    version: String,
    method: String,
    source: String,
    effective_from: NaiveDate,
    effective_to: Option<NaiveDate>,
    parameters: Value,
}

#[derive(Debug, Deserialize)]
struct MethodologyApproval {
    module: String,
    review_reference: String,
}

#[derive(Debug, Deserialize)]
struct MethodologyFilter {
    module: String,
}

fn module_name(value: &str) -> Result<&'static str, ApiError> {
    match value {
        "assets" => Ok("assets"),
        "labor" => Ok("labor"),
        "costing" => Ok("costing"),
        _ => Err(ApiError::Validation("The methodology module is invalid.")),
    }
}

fn permission(module: &str, action: &str) -> Result<String, ApiError> {
    let module = module_name(module)?;
    if !matches!(action, "view" | "manage" | "approve" | "calculate") {
        return Err(ApiError::Internal);
    }
    Ok(format!("company.{module}.{action}"))
}

fn supported_method(module: &str, method: &str, parameters: &Value) -> bool {
    match (module, method) {
        ("assets", "straight_line_monthly") => {
            parameters.get("rounding").and_then(Value::as_str)
                == Some("exact_minor_unit_distribution")
                && parameters.get("period_convention").and_then(Value::as_str)
                    == Some("full_calendar_months")
        }
        ("labor", "recorded_result") => true,
        ("costing", "component_sum") => true,
        _ => false,
    }
}

fn methodology_value(row: MethodologyRow) -> Value {
    json!({
        "id": row.id,
        "module": row.module,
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

async fn get_methodology(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    methodology_id: Uuid,
    module: &str,
) -> Result<MethodologyRow, ApiError> {
    sqlx::query_as::<_, MethodologyRow>(
        "SELECT id, module, code, version, method, source, effective_from, effective_to, parameters, status, created_by, created_at, approved_by, approved_at, review_reference \
         FROM business_methodologies WHERE company_id = $1 AND id = $2 AND module = $3",
    )
    .bind(company_id)
    .bind(methodology_id)
    .bind(module)
    .fetch_optional(pool)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)
}

fn validate_text(value: &str, max_length: usize) -> bool {
    let value = value.trim();
    !value.is_empty() && value.len() <= max_length
}

fn parse_decimal(value: &str, allow_zero: bool) -> Result<Decimal, ApiError> {
    let parsed = Decimal::from_str_exact(value)
        .map_err(|_| ApiError::Validation("A decimal amount is invalid."))?;
    if parsed.is_sign_negative()
        || (!allow_zero && parsed.is_zero())
        || parsed.normalize().scale() > MAX_DECIMAL_SCALE
    {
        return Err(ApiError::Validation(
            "A decimal amount is outside supported bounds.",
        ));
    }
    Ok(parsed)
}

async fn require_enabled_currency(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    currency_code: &str,
) -> Result<(), ApiError> {
    let enabled = sqlx::query_scalar::<_, bool>(
        "SELECT enabled FROM company_currencies WHERE company_id = $1 AND currency_code = $2",
    )
    .bind(company_id)
    .bind(currency_code)
    .fetch_optional(pool)
    .await
    .map_err(database_error)?;
    if enabled == Some(true) {
        Ok(())
    } else {
        Err(ApiError::Validation(
            "The currency is not enabled for this company.",
        ))
    }
}

fn decimal_string(value: Decimal) -> String {
    value.normalize().to_string()
}

fn amount_units(value: Decimal) -> Result<i128, ApiError> {
    let scaled = value
        .checked_mul(Decimal::from(100_000_000_i64))
        .ok_or(ApiError::Validation("The amount exceeds supported bounds."))?;
    let units = scaled
        .to_i128()
        .ok_or(ApiError::Validation("The amount exceeds supported bounds."))?;
    if Decimal::from_i128_with_scale(units, MAX_DECIMAL_SCALE) != value {
        return Err(ApiError::Validation(
            "The amount cannot be represented exactly at the supported scale.",
        ));
    }
    Ok(units)
}

fn units_amount(units: i128) -> Decimal {
    Decimal::from_i128_with_scale(units, MAX_DECIMAL_SCALE)
}

fn exact_quotient(numerator: Decimal, denominator: Decimal) -> Result<Decimal, ApiError> {
    let quotient = numerator
        .checked_div(denominator)
        .ok_or(ApiError::Validation(
            "The unit cost cannot be calculated exactly.",
        ))?;
    if quotient.normalize().scale() > MAX_DECIMAL_SCALE
        || quotient.checked_mul(denominator) != Some(numerator)
    {
        return Err(ApiError::Validation(
            "The unit cost cannot be represented exactly at the supported scale.",
        ));
    }
    Ok(quotient)
}

async fn list_methodologies(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Query(filter): Query<MethodologyFilter>,
) -> Result<Json<Vec<Value>>, ApiError> {
    let module = module_name(&filter.module)?;
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        &permission(module, "view")?,
    )
    .await?;
    let rows = sqlx::query_as::<_, MethodologyRow>(
        "SELECT id, module, code, version, method, source, effective_from, effective_to, parameters, status, created_by, created_at, approved_by, approved_at, review_reference \
         FROM business_methodologies WHERE company_id = $1 AND module = $2 ORDER BY code, version DESC",
    )
    .bind(company_id)
    .bind(module)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(methodology_value).collect()))
}

async fn create_methodology(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(input): Json<MethodologyInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let module = module_name(&input.module)?;
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        &permission(module, "manage")?,
    )
    .await?;
    if !validate_text(&input.code, 80)
        || !validate_text(&input.version, 50)
        || !validate_text(&input.source, 500)
        || !supported_method(module, input.method.trim(), &input.parameters)
        || !input.parameters.is_object()
        || input
            .effective_to
            .is_some_and(|end| end < input.effective_from)
    {
        return Err(ApiError::Validation(
            "The methodology fields or method parameters are invalid.",
        ));
    }

    let id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query(
        "INSERT INTO business_methodologies (id, company_id, module, code, version, method, source, effective_from, effective_to, parameters, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(id)
    .bind(company_id)
    .bind(module)
    .bind(input.code.trim())
    .bind(input.version.trim())
    .bind(input.method.trim())
    .bind(input.source.trim())
    .bind(input.effective_from)
    .bind(input.effective_to)
    .bind(input.parameters)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "business_methodology.created",
        "business_methodology",
        Some(id.to_string()),
        json!({"module": module, "code": input.code.trim(), "version": input.version.trim()}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    let row = get_methodology(state.pool(), company_id, id, module).await?;
    Ok((StatusCode::CREATED, Json(methodology_value(row))))
}

async fn approve_methodology(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, methodology_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<MethodologyApproval>,
) -> Result<Json<Value>, ApiError> {
    let module = module_name(&input.module)?;
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        &permission(module, "approve")?,
    )
    .await?;
    if !validate_text(&input.review_reference, 200) {
        return Err(ApiError::Validation("A review reference is required."));
    }

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let updated = sqlx::query_as::<_, MethodologyRow>(
        "UPDATE business_methodologies SET status = 'approved', approved_by = $4, approved_at = now(), review_reference = $5 \
         WHERE company_id = $1 AND id = $2 AND module = $3 AND status = 'draft' \
         RETURNING id, module, code, version, method, source, effective_from, effective_to, parameters, status, created_by, created_at, approved_by, approved_at, review_reference",
    )
    .bind(company_id)
    .bind(methodology_id)
    .bind(module)
    .bind(principal.user_id)
    .bind(input.review_reference.trim())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?;
    let Some(row) = updated else {
        let exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM business_methodologies WHERE company_id = $1 AND id = $2 AND module = $3)",
        )
        .bind(company_id)
        .bind(methodology_id)
        .bind(module)
        .fetch_one(&mut *transaction)
        .await
        .map_err(database_error)?;
        return Err(if exists {
            ApiError::Conflict
        } else {
            ApiError::NotFound
        });
    };
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "business_methodology.approved",
        "business_methodology",
        Some(methodology_id.to_string()),
        json!({"module": module, "review_reference": input.review_reference.trim()}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok(Json(methodology_value(row)))
}

#[derive(Debug, Deserialize)]
struct AssetInput {
    code: String,
    name: String,
    acquisition_date: NaiveDate,
    available_for_use_date: NaiveDate,
    cost: String,
    residual_value: String,
    useful_life_months: i32,
    currency_code: String,
    methodology_id: Uuid,
}

#[derive(Debug, FromRow)]
struct AssetRow {
    id: Uuid,
    code: String,
    name: String,
    acquisition_date: NaiveDate,
    available_for_use_date: NaiveDate,
    cost: Decimal,
    residual_value: Decimal,
    useful_life_months: i32,
    currency_code: String,
    methodology_id: Uuid,
    status: String,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

fn asset_value(row: AssetRow) -> Value {
    json!({
        "id": row.id,
        "code": row.code,
        "name": row.name,
        "acquisition_date": row.acquisition_date,
        "available_for_use_date": row.available_for_use_date,
        "cost": decimal_string(row.cost),
        "residual_value": decimal_string(row.residual_value),
        "useful_life_months": row.useful_life_months,
        "currency_code": row.currency_code.trim(),
        "methodology_id": row.methodology_id,
        "status": row.status,
        "created_by": row.created_by,
        "created_at": row.created_at,
    })
}

async fn list_assets(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<Value>>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.assets.view").await?;
    let rows = sqlx::query_as::<_, AssetRow>(
        "SELECT id, code, name, acquisition_date, available_for_use_date, cost, residual_value, useful_life_months, currency_code, methodology_id, status, created_by, created_at \
         FROM fixed_assets WHERE company_id = $1 ORDER BY code",
    )
    .bind(company_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(asset_value).collect()))
}

async fn create_asset(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(input): Json<AssetInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.assets.manage",
    )
    .await?;
    let cost = parse_decimal(&input.cost, false)?;
    let residual = parse_decimal(&input.residual_value, true)?;
    if !validate_text(&input.code, 80)
        || !validate_text(&input.name, 200)
        || input.available_for_use_date < input.acquisition_date
        || !(1..=1200).contains(&input.useful_life_months)
        || residual > cost
        || input.currency_code.len() != 3
    {
        return Err(ApiError::Validation("The fixed asset fields are invalid."));
    }
    let currency_code = input.currency_code.trim().to_ascii_uppercase();
    require_enabled_currency(state.pool(), company_id, &currency_code).await?;
    let methodology =
        get_methodology(state.pool(), company_id, input.methodology_id, "assets").await?;
    if methodology.method != "straight_line_monthly" {
        return Err(ApiError::Validation(
            "The asset methodology is unsupported.",
        ));
    }

    let id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query(
        "INSERT INTO fixed_assets (id, company_id, code, name, acquisition_date, available_for_use_date, cost, residual_value, useful_life_months, currency_code, methodology_id, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(id)
    .bind(company_id)
    .bind(input.code.trim())
    .bind(input.name.trim())
    .bind(input.acquisition_date)
    .bind(input.available_for_use_date)
    .bind(cost)
    .bind(residual)
    .bind(input.useful_life_months)
    .bind(currency_code)
    .bind(input.methodology_id)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "fixed_asset.created",
        "fixed_asset",
        Some(id.to_string()),
        json!({"code": input.code.trim(), "methodology_id": input.methodology_id}),
    )
    .await
    .map_err(database_error)?;
    let row = sqlx::query_as::<_, AssetRow>(
        "SELECT id, code, name, acquisition_date, available_for_use_date, cost, residual_value, useful_life_months, currency_code, methodology_id, status, created_by, created_at \
         FROM fixed_assets WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(asset_value(row))))
}

#[derive(Debug, Deserialize)]
struct DepreciationRequest {
    through: NaiveDate,
}

#[derive(Debug, FromRow)]
struct DepreciationSource {
    code: String,
    available_for_use_date: NaiveDate,
    cost: Decimal,
    residual_value: Decimal,
    useful_life_months: i32,
    methodology_id: Uuid,
    method: String,
    version: String,
    effective_from: NaiveDate,
    effective_to: Option<NaiveDate>,
    parameters: Value,
    methodology_status: String,
    asset_status: String,
}

#[derive(Debug, Deserialize)]
struct AssetMovementInput {
    movement_type: String,
    effective_date: NaiveDate,
    amount: String,
    source_reference: String,
    description: String,
}

#[derive(Debug, FromRow)]
struct AssetMovementRow {
    id: Uuid,
    effective_date: NaiveDate,
    amount: Decimal,
    source_reference: String,
    description: String,
}

fn asset_movement_value(row: AssetMovementRow) -> Value {
    json!({
        "id": row.id,
        "effective_date": row.effective_date,
        "movement_type": "improvement",
        "amount": decimal_string(row.amount),
        "source_reference": row.source_reference,
        "description": row.description,
    })
}

#[derive(Debug, FromRow)]
struct DepreciationRunRow {
    id: Uuid,
    asset_id: Uuid,
    methodology_id: Uuid,
    methodology_version: String,
    through_date: NaiveDate,
    depreciation_total: Decimal,
    periods: Value,
    generated_by: Uuid,
    generated_at: DateTime<Utc>,
}

fn depreciation_run_value(row: DepreciationRunRow) -> Value {
    json!({
        "id": row.id,
        "asset_id": row.asset_id,
        "methodology_id": row.methodology_id,
        "methodology_version": row.methodology_version,
        "through_date": row.through_date,
        "depreciation_total": decimal_string(row.depreciation_total),
        "periods": row.periods,
        "generated_by": row.generated_by,
        "generated_at": row.generated_at,
    })
}

fn depreciation_periods(
    cost: Decimal,
    residual: Decimal,
    useful_life_months: i32,
    available_for_use_date: NaiveDate,
    through: NaiveDate,
    movements: &[AssetMovementRow],
) -> Result<(Vec<Value>, Decimal), ApiError> {
    if through < available_for_use_date || useful_life_months <= 0 {
        return Err(ApiError::Validation("The depreciation range is invalid."));
    }
    let month_count = (through.year() - available_for_use_date.year()) * 12
        + through.month() as i32
        - available_for_use_date.month() as i32
        + 1;
    let count = month_count.min(useful_life_months);
    let depreciable_units = amount_units(cost)? - amount_units(residual)?;
    if depreciable_units < 0 {
        return Err(ApiError::Validation("The depreciable amount is invalid."));
    }
    let base_units = depreciable_units / i128::from(useful_life_months);
    let remainder_units = depreciable_units % i128::from(useful_life_months);
    let mut accumulated_units = 0_i128;
    let mut movement_schedules = Vec::with_capacity(movements.len());
    let first_month = NaiveDate::from_ymd_opt(
        available_for_use_date.year(),
        available_for_use_date.month(),
        1,
    )
    .ok_or(ApiError::Validation("The depreciation date is invalid."))?;
    for movement in movements {
        if movement.effective_date < available_for_use_date {
            return Err(ApiError::Validation(
                "An asset improvement predates its in-use date.",
            ));
        }
        let start_index = (movement.effective_date.year() - available_for_use_date.year()) * 12
            + movement.effective_date.month() as i32
            - available_for_use_date.month() as i32;
        if start_index < 0 || start_index >= useful_life_months {
            return Err(ApiError::Validation(
                "An asset improvement is outside its useful life.",
            ));
        }
        let remaining_months = useful_life_months - start_index;
        let units = amount_units(movement.amount)?;
        let quotient = units / i128::from(remaining_months);
        let remainder = units % i128::from(remaining_months);
        movement_schedules.push((movement, start_index, quotient, remainder));
    }
    let mut periods = Vec::with_capacity(count as usize);

    for index in 0..count {
        let month_start = first_month
            .checked_add_months(Months::new(index as u32))
            .ok_or(ApiError::Validation("The depreciation date is invalid."))?;
        let mut period_units = base_units + if index < remainder_units as i32 { 1 } else { 0 };
        let mut movement_periods = Vec::new();
        let mut cumulative_movement_units = 0_i128;
        for (movement, start_index, quotient, remainder) in &movement_schedules {
            if index >= *start_index {
                let movement_period_index = index - *start_index;
                let movement_units = quotient
                    + if movement_period_index < *remainder as i32 {
                        1
                    } else {
                        0
                    };
                period_units =
                    period_units
                        .checked_add(movement_units)
                        .ok_or(ApiError::Validation(
                            "The depreciation amount exceeds supported bounds.",
                        ))?;
                cumulative_movement_units = cumulative_movement_units
                    .checked_add(amount_units(movement.amount)?)
                    .ok_or(ApiError::Validation(
                        "The asset cost exceeds supported bounds.",
                    ))?;
                movement_periods.push(json!({
                    "movement_id": movement.id,
                    "amount": decimal_string(units_amount(movement_units)),
                }));
            }
        }
        accumulated_units =
            accumulated_units
                .checked_add(period_units)
                .ok_or(ApiError::Validation(
                    "The depreciation total exceeds supported bounds.",
                ))?;
        let amount = units_amount(period_units);
        let accumulated = units_amount(accumulated_units);
        let net_book_value =
            units_amount(amount_units(cost)? + cumulative_movement_units - accumulated_units);
        periods.push(json!({
            "period_start": month_start,
            "depreciation_amount": decimal_string(amount),
            "accumulated_depreciation": decimal_string(accumulated),
            "net_book_value": decimal_string(net_book_value),
            "movement_depreciation": movement_periods,
        }));
    }
    Ok((periods, units_amount(accumulated_units)))
}

async fn generate_depreciation_schedule(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, asset_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<DepreciationRequest>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.assets.manage",
    )
    .await?;
    let source = sqlx::query_as::<_, DepreciationSource>(
        "SELECT a.code, a.available_for_use_date, a.cost, a.residual_value, a.useful_life_months, a.methodology_id, \
         m.method, m.version, m.effective_from, m.effective_to, m.parameters, m.status AS methodology_status, a.status AS asset_status \
         FROM fixed_assets a JOIN business_methodologies m ON m.company_id = a.company_id AND m.id = a.methodology_id \
         WHERE a.company_id = $1 AND a.id = $2 AND m.module = 'assets'",
    )
    .bind(company_id)
    .bind(asset_id)
    .fetch_optional(state.pool())
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if source.methodology_status != "approved" {
        return Err(ApiError::Conflict);
    }
    if source.asset_status != "active"
        || source.method != "straight_line_monthly"
        || source.parameters.get("rounding").and_then(Value::as_str)
            != Some("exact_minor_unit_distribution")
        || source
            .parameters
            .get("period_convention")
            .and_then(Value::as_str)
            != Some("full_calendar_months")
        || source.effective_from > source.available_for_use_date
        || source.effective_to.is_some_and(|end| end < input.through)
    {
        return Err(ApiError::Validation(
            "The approved asset methodology does not cover this schedule.",
        ));
    }

    let movements = sqlx::query_as::<_, AssetMovementRow>(
        "SELECT id, effective_date, amount, source_reference, description \
         FROM asset_movements WHERE company_id = $1 AND asset_id = $2 AND effective_date <= $3 ORDER BY effective_date, id",
    )
    .bind(company_id)
    .bind(asset_id)
    .bind(input.through)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    let source_snapshot = json!({
        "asset_id": asset_id,
        "asset_code": source.code,
        "cost": decimal_string(source.cost),
        "residual_value": decimal_string(source.residual_value),
        "useful_life_months": source.useful_life_months,
        "methodology_id": source.methodology_id,
        "methodology_version": source.version,
        "movements": movements.iter().map(|movement| json!({
            "id": movement.id,
            "effective_date": movement.effective_date,
            "amount": decimal_string(movement.amount),
            "source_reference": movement.source_reference,
            "description": movement.description,
        })).collect::<Vec<_>>(),
    });
    let source_fingerprint =
        Sha256::digest(serde_json::to_vec(&source_snapshot).map_err(|_| ApiError::Internal)?)
            .to_vec();
    if let Some(existing) = sqlx::query_as::<_, DepreciationRunRow>(
        "SELECT id, asset_id, methodology_id, methodology_version, through_date, depreciation_total, periods, generated_by, generated_at \
         FROM asset_depreciation_runs WHERE company_id = $1 AND asset_id = $2 AND methodology_id = $3 AND through_date = $4 AND source_fingerprint = $5 AND source_snapshot = $6",
    )
    .bind(company_id)
    .bind(asset_id)
    .bind(source.methodology_id)
    .bind(input.through)
    .bind(&source_fingerprint)
    .bind(&source_snapshot)
    .fetch_optional(state.pool())
    .await
    .map_err(database_error)?
    {
        return Ok((StatusCode::OK, Json(depreciation_run_value(existing))));
    }

    let (periods, depreciation_total) = depreciation_periods(
        source.cost,
        source.residual_value,
        source.useful_life_months,
        source.available_for_use_date,
        input.through,
        &movements,
    )?;
    let periods_json = Value::Array(periods);
    let id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let inserted = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO asset_depreciation_runs (id, company_id, asset_id, methodology_id, methodology_version, through_date, depreciation_total, source_snapshot, source_fingerprint, periods, generated_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
         ON CONFLICT (company_id, asset_id, methodology_id, through_date, source_fingerprint) DO NOTHING \
         RETURNING id",
    )
    .bind(id)
    .bind(company_id)
    .bind(asset_id)
    .bind(source.methodology_id)
    .bind(&source.version)
    .bind(input.through)
    .bind(depreciation_total)
    .bind(&source_snapshot)
    .bind(&source_fingerprint)
    .bind(periods_json.clone())
    .bind(principal.user_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?;
    if inserted.is_none() {
        transaction.commit().await.map_err(database_error)?;
        let existing = sqlx::query_as::<_, DepreciationRunRow>(
            "SELECT id, asset_id, methodology_id, methodology_version, through_date, depreciation_total, periods, generated_by, generated_at \
             FROM asset_depreciation_runs WHERE company_id = $1 AND asset_id = $2 AND methodology_id = $3 AND through_date = $4 AND source_fingerprint = $5 AND source_snapshot = $6",
        )
        .bind(company_id)
        .bind(asset_id)
        .bind(source.methodology_id)
        .bind(input.through)
        .bind(&source_fingerprint)
        .bind(&source_snapshot)
        .fetch_one(state.pool())
        .await
        .map_err(database_error)?;
        return Ok((StatusCode::OK, Json(depreciation_run_value(existing))));
    }
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "fixed_asset.depreciation_schedule.generated",
        "asset_depreciation_run",
        Some(id.to_string()),
        json!({"asset_code": source.code, "methodology_version": source.version, "through": input.through}),
    )
    .await
    .map_err(database_error)?;
    let row = sqlx::query_as::<_, DepreciationRunRow>(
        "SELECT id, asset_id, methodology_id, methodology_version, through_date, depreciation_total, periods, generated_by, generated_at \
         FROM asset_depreciation_runs WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(depreciation_run_value(row))))
}

async fn create_asset_movement(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, asset_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<AssetMovementInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.assets.manage",
    )
    .await?;
    let amount = parse_decimal(&input.amount, false)?;
    if input.movement_type != "improvement"
        || !validate_text(&input.source_reference, 200)
        || !validate_text(&input.description, 500)
    {
        return Err(ApiError::Validation(
            "The asset movement fields are invalid.",
        ));
    }
    let asset = sqlx::query_as::<_, (NaiveDate, i32, Uuid, String, String, NaiveDate, Option<NaiveDate>, String)>(
        "SELECT a.available_for_use_date, a.useful_life_months, a.methodology_id, m.status, m.method, m.effective_from, m.effective_to, m.version \
         FROM fixed_assets a JOIN business_methodologies m ON m.company_id = a.company_id AND m.id = a.methodology_id \
         WHERE a.company_id = $1 AND a.id = $2 AND a.status = 'active' AND m.module = 'assets'",
    )
    .bind(company_id)
    .bind(asset_id)
    .fetch_optional(state.pool())
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    let month_offset = (input.effective_date.year() - asset.0.year()) * 12
        + input.effective_date.month() as i32
        - asset.0.month() as i32;
    if asset.3 != "approved"
        || asset.4 != "straight_line_monthly"
        || input.effective_date < asset.0
        || month_offset < 0
        || month_offset >= asset.1
        || asset.5 > input.effective_date
        || asset.6.is_some_and(|end| end < input.effective_date)
    {
        return Err(ApiError::Conflict);
    }
    let id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query(
        "INSERT INTO asset_movements (id, company_id, asset_id, methodology_id, movement_type, effective_date, amount, source_reference, description, created_by) \
         VALUES ($1, $2, $3, $4, 'improvement', $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(company_id)
    .bind(asset_id)
    .bind(asset.2)
    .bind(input.effective_date)
    .bind(amount)
    .bind(input.source_reference.trim())
    .bind(input.description.trim())
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "fixed_asset.movement.recorded",
        "asset_movement",
        Some(id.to_string()),
        json!({"asset_id": asset_id, "movement_type": input.movement_type, "effective_date": input.effective_date, "methodology_version": asset.7}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": id,
            "asset_id": asset_id,
            "movement_type": "improvement",
            "effective_date": input.effective_date,
            "amount": decimal_string(amount),
            "source_reference": input.source_reference.trim(),
            "description": input.description.trim(),
            "methodology_id": asset.2,
            "methodology_version": asset.7,
            "created_by": principal.user_id,
        })),
    ))
}

async fn list_asset_movements(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, asset_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Vec<Value>>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.assets.view").await?;
    let rows = sqlx::query_as::<_, AssetMovementRow>(
        "SELECT id, effective_date, amount, source_reference, description FROM asset_movements \
         WHERE company_id = $1 AND asset_id = $2 ORDER BY effective_date, id",
    )
    .bind(company_id)
    .bind(asset_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(asset_movement_value).collect()))
}

#[derive(Debug, Deserialize)]
struct EmployeeInput {
    employee_code: String,
    display_name: String,
    job_title: String,
    hire_date: NaiveDate,
    status: Option<String>,
}

#[derive(Debug, FromRow)]
struct EmployeeRow {
    id: Uuid,
    employee_code: String,
    display_name: String,
    job_title: String,
    hire_date: NaiveDate,
    termination_date: Option<NaiveDate>,
    status: String,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

fn employee_value(row: EmployeeRow) -> Value {
    json!({
        "id": row.id,
        "employee_code": row.employee_code,
        "display_name": row.display_name,
        "job_title": row.job_title,
        "hire_date": row.hire_date,
        "termination_date": row.termination_date,
        "status": row.status,
        "created_by": row.created_by,
        "created_at": row.created_at,
    })
}

async fn list_employees(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<Value>>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.labor.view").await?;
    let rows = sqlx::query_as::<_, EmployeeRow>(
        "SELECT id, employee_code, display_name, job_title, hire_date, termination_date, status, created_by, created_at \
         FROM labor_employees WHERE company_id = $1 ORDER BY employee_code",
    )
    .bind(company_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(employee_value).collect()))
}

async fn create_employee(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(input): Json<EmployeeInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.labor.manage")
        .await?;
    let status = input.status.as_deref().unwrap_or("active");
    if !validate_text(&input.employee_code, 80)
        || !validate_text(&input.display_name, 200)
        || !validate_text(&input.job_title, 200)
        || !matches!(status, "active" | "inactive")
    {
        return Err(ApiError::Validation("The employee fields are invalid."));
    }
    let id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query(
        "INSERT INTO labor_employees (id, company_id, employee_code, display_name, job_title, hire_date, status, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(company_id)
    .bind(input.employee_code.trim())
    .bind(input.display_name.trim())
    .bind(input.job_title.trim())
    .bind(input.hire_date)
    .bind(status)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "labor_employee.created",
        "labor_employee",
        Some(id.to_string()),
        json!({"fields": ["employee_code", "display_name", "job_title", "hire_date", "status"]}),
    )
    .await
    .map_err(database_error)?;
    let row = sqlx::query_as::<_, EmployeeRow>(
        "SELECT id, employee_code, display_name, job_title, hire_date, termination_date, status, created_by, created_at \
         FROM labor_employees WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(employee_value(row))))
}

#[derive(Debug, Deserialize)]
struct SalaryHistoryInput {
    effective_from: NaiveDate,
    base_salary: String,
    currency_code: String,
    source_reference: String,
}

#[derive(Debug, FromRow)]
struct SalaryHistoryRow {
    id: Uuid,
    employee_id: Uuid,
    effective_from: NaiveDate,
    base_salary: Decimal,
    currency_code: String,
    source_reference: String,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

fn salary_history_value(row: SalaryHistoryRow) -> Value {
    json!({
        "id": row.id,
        "employee_id": row.employee_id,
        "effective_from": row.effective_from,
        "base_salary": decimal_string(row.base_salary),
        "currency_code": row.currency_code.trim(),
        "source_reference": row.source_reference,
        "created_by": row.created_by,
        "created_at": row.created_at,
    })
}

async fn list_salary_history(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, employee_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Vec<Value>>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.labor.view").await?;
    let rows = sqlx::query_as::<_, SalaryHistoryRow>(
        "SELECT id, employee_id, effective_from, base_salary, currency_code, source_reference, created_by, created_at \
         FROM labor_salary_history WHERE company_id = $1 AND employee_id = $2 ORDER BY effective_from DESC",
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(salary_history_value).collect()))
}

async fn create_salary_history(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, employee_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<SalaryHistoryInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.labor.manage")
        .await?;
    let base_salary = parse_decimal(&input.base_salary, true)?;
    if !validate_text(&input.currency_code, 3)
        || !validate_text(&input.source_reference, 200)
        || input.currency_code.trim().len() != 3
    {
        return Err(ApiError::Validation(
            "The salary history fields are invalid.",
        ));
    }
    let currency_code = input.currency_code.trim().to_ascii_uppercase();
    require_enabled_currency(state.pool(), company_id, &currency_code).await?;
    let hire_date = sqlx::query_scalar::<_, NaiveDate>(
        "SELECT hire_date FROM labor_employees WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_optional(state.pool())
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if input.effective_from < hire_date {
        return Err(ApiError::Validation(
            "A salary cannot predate the employment start.",
        ));
    }

    let id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query(
        "INSERT INTO labor_salary_history (id, company_id, employee_id, effective_from, base_salary, currency_code, source_reference, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(company_id)
    .bind(employee_id)
    .bind(input.effective_from)
    .bind(base_salary)
    .bind(currency_code)
    .bind(input.source_reference.trim())
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "labor_salary_history.created",
        "labor_salary_history",
        Some(id.to_string()),
        json!({"employee_id": employee_id, "effective_from": input.effective_from, "currency_code": input.currency_code.trim().to_ascii_uppercase()}),
    )
    .await
    .map_err(database_error)?;
    let row = sqlx::query_as::<_, SalaryHistoryRow>(
        "SELECT id, employee_id, effective_from, base_salary, currency_code, source_reference, created_by, created_at \
         FROM labor_salary_history WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(salary_history_value(row))))
}

#[derive(Debug, Deserialize)]
struct LaborCalculationInput {
    calculation_type: String,
    methodology_id: Uuid,
    period_start: NaiveDate,
    period_end: NaiveDate,
    inputs: Value,
    result_amount: String,
    currency_code: String,
}

#[derive(Debug, FromRow)]
struct LaborCalculationRow {
    id: Uuid,
    employee_id: Uuid,
    calculation_type: String,
    methodology_id: Uuid,
    methodology_version: String,
    period_start: NaiveDate,
    period_end: NaiveDate,
    inputs: Value,
    result_amount: Decimal,
    currency_code: String,
    generated_by: Uuid,
    generated_at: DateTime<Utc>,
}

fn labor_calculation_value(row: LaborCalculationRow) -> Value {
    json!({
        "id": row.id,
        "employee_id": row.employee_id,
        "calculation_type": row.calculation_type,
        "methodology_id": row.methodology_id,
        "methodology_version": row.methodology_version,
        "period_start": row.period_start,
        "period_end": row.period_end,
        "inputs": row.inputs,
        "result_amount": decimal_string(row.result_amount),
        "currency_code": row.currency_code.trim(),
        "generated_by": row.generated_by,
        "generated_at": row.generated_at,
    })
}

async fn list_labor_calculations(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, employee_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Vec<Value>>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.labor.view").await?;
    let rows = sqlx::query_as::<_, LaborCalculationRow>(
        "SELECT id, employee_id, calculation_type, methodology_id, methodology_version, period_start, period_end, inputs, result_amount, currency_code, generated_by, generated_at \
         FROM labor_calculations WHERE company_id = $1 AND employee_id = $2 ORDER BY period_start DESC, id",
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(
        rows.into_iter().map(labor_calculation_value).collect(),
    ))
}

async fn create_labor_calculation(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, employee_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<LaborCalculationInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.labor.calculate",
    )
    .await?;
    let result_amount = parse_decimal(&input.result_amount, true)?;
    let module_method =
        get_methodology(state.pool(), company_id, input.methodology_id, "labor").await?;
    if input.period_end < input.period_start
        || !validate_text(&input.calculation_type, 80)
        || !validate_text(&input.currency_code, 3)
        || input.currency_code.trim().len() != 3
        || !input.inputs.is_object()
        || module_method.status != "approved"
        || module_method.method != "recorded_result"
        || module_method.effective_from > input.period_start
        || module_method
            .effective_to
            .is_some_and(|end| end < input.period_end)
    {
        return Err(ApiError::Validation(
            "The labor calculation or approved methodology is invalid.",
        ));
    }
    let salary_basis = input
        .inputs
        .get("base_salary")
        .and_then(Value::as_str)
        .ok_or(ApiError::Validation(
            "The calculation inputs must include the effective base salary.",
        ))?;
    let salary_basis = parse_decimal(salary_basis, true)?;
    let salary = sqlx::query_as::<_, (Decimal, String)>(
        "SELECT s.base_salary, s.currency_code FROM labor_salary_history s \
         JOIN labor_employees e ON e.company_id = s.company_id AND e.id = s.employee_id \
         WHERE s.company_id = $1 AND s.employee_id = $2 AND s.effective_from <= $3 AND e.hire_date <= $3 \
         ORDER BY s.effective_from DESC LIMIT 1",
    )
    .bind(company_id)
    .bind(employee_id)
    .bind(input.period_start)
    .fetch_optional(state.pool())
    .await
    .map_err(database_error)?
    .ok_or(ApiError::Validation(
        "No salary basis is effective at the start of this calculation.",
    ))?;
    if salary.0 != salary_basis
        || salary.1.trim() != input.currency_code.trim().to_ascii_uppercase()
    {
        return Err(ApiError::Validation(
            "The calculation salary basis does not match the employee history.",
        ));
    }

    let id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query(
        "INSERT INTO labor_calculations (id, company_id, employee_id, calculation_type, methodology_id, methodology_version, period_start, period_end, inputs, result_amount, currency_code, generated_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(id)
    .bind(company_id)
    .bind(employee_id)
    .bind(input.calculation_type.trim())
    .bind(input.methodology_id)
    .bind(&module_method.version)
    .bind(input.period_start)
    .bind(input.period_end)
    .bind(input.inputs)
    .bind(result_amount)
    .bind(input.currency_code.trim().to_ascii_uppercase())
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "labor_calculation.recorded",
        "labor_calculation",
        Some(id.to_string()),
        json!({"employee_id": employee_id, "calculation_type": input.calculation_type.trim(), "methodology_version": module_method.version}),
    )
    .await
    .map_err(database_error)?;
    let row = sqlx::query_as::<_, LaborCalculationRow>(
        "SELECT id, employee_id, calculation_type, methodology_id, methodology_version, period_start, period_end, inputs, result_amount, currency_code, generated_by, generated_at \
         FROM labor_calculations WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(labor_calculation_value(row))))
}

#[derive(Debug, Deserialize)]
struct CostComponentInput {
    code: String,
    description: String,
    component_type: String,
    quantity: String,
    unit_amount: String,
    allocation_basis: String,
}

#[derive(Debug, Deserialize)]
struct CostStructureInput {
    code: String,
    version: String,
    name: String,
    output_unit: String,
    methodology_id: Uuid,
    currency_code: String,
    components: Vec<CostComponentInput>,
}

#[derive(Debug, FromRow)]
struct CostStructureRow {
    id: Uuid,
    code: String,
    version: String,
    name: String,
    output_unit: String,
    methodology_id: Uuid,
    methodology_version: String,
    currency_code: String,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

fn cost_structure_value(row: CostStructureRow) -> Value {
    json!({
        "id": row.id,
        "code": row.code,
        "version": row.version,
        "name": row.name,
        "output_unit": row.output_unit,
        "methodology_id": row.methodology_id,
        "methodology_version": row.methodology_version,
        "currency_code": row.currency_code.trim(),
        "created_by": row.created_by,
        "created_at": row.created_at,
    })
}

async fn list_cost_structures(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<Value>>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.costing.view")
        .await?;
    let rows = sqlx::query_as::<_, CostStructureRow>(
        "SELECT s.id, s.code, s.version, s.name, s.output_unit, s.methodology_id, m.version AS methodology_version, s.currency_code, s.created_by, s.created_at \
         FROM cost_structures s JOIN business_methodologies m ON m.company_id = s.company_id AND m.id = s.methodology_id \
         WHERE s.company_id = $1 ORDER BY s.code, s.version DESC",
    )
    .bind(company_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(cost_structure_value).collect()))
}

async fn create_cost_structure(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(input): Json<CostStructureInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.costing.manage",
    )
    .await?;
    if !validate_text(&input.code, 80)
        || !validate_text(&input.version, 50)
        || !validate_text(&input.name, 200)
        || !validate_text(&input.output_unit, 50)
        || !validate_text(&input.currency_code, 3)
        || input.currency_code.trim().len() != 3
        || input.components.is_empty()
        || input.components.len() > 200
    {
        return Err(ApiError::Validation(
            "The cost structure fields are invalid.",
        ));
    }
    let currency_code = input.currency_code.trim().to_ascii_uppercase();
    require_enabled_currency(state.pool(), company_id, &currency_code).await?;
    let methodology =
        get_methodology(state.pool(), company_id, input.methodology_id, "costing").await?;
    if methodology.status != "approved" || methodology.method != "component_sum" {
        return Err(ApiError::Conflict);
    }
    let mut component_values = Vec::with_capacity(input.components.len());
    for (index, component) in input.components.iter().enumerate() {
        if !validate_text(&component.code, 80)
            || !validate_text(&component.description, 200)
            || !matches!(
                component.component_type.as_str(),
                "material" | "direct_labor" | "overhead"
            )
            || index >= 200
        {
            return Err(ApiError::Validation("A cost component is invalid."));
        }
        let quantity = parse_decimal(&component.quantity, true)?;
        let unit_amount = parse_decimal(&component.unit_amount, true)?;
        let allocation_basis = parse_decimal(&component.allocation_basis, false)?;
        component_values.push((quantity, unit_amount, allocation_basis));
    }

    let structure_id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query(
        "INSERT INTO cost_structures (id, company_id, code, version, name, output_unit, methodology_id, currency_code, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(structure_id)
    .bind(company_id)
    .bind(input.code.trim())
    .bind(input.version.trim())
    .bind(input.name.trim())
    .bind(input.output_unit.trim())
    .bind(input.methodology_id)
    .bind(currency_code)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;

    for (index, (component, (quantity, unit_amount, allocation_basis))) in
        input.components.iter().zip(component_values).enumerate()
    {
        sqlx::query(
            "INSERT INTO cost_structure_components (id, company_id, structure_id, line_number, code, description, component_type, quantity, unit_amount, allocation_basis) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(Uuid::new_v4())
        .bind(company_id)
        .bind(structure_id)
        .bind(index as i32 + 1)
        .bind(component.code.trim())
        .bind(component.description.trim())
        .bind(component.component_type.trim())
        .bind(quantity)
        .bind(unit_amount)
        .bind(allocation_basis)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    }
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "cost_structure.created",
        "cost_structure",
        Some(structure_id.to_string()),
        json!({"code": input.code.trim(), "version": input.version.trim(), "component_count": input.components.len(), "methodology_version": methodology.version}),
    )
    .await
    .map_err(database_error)?;
    let row = sqlx::query_as::<_, CostStructureRow>(
        "SELECT s.id, s.code, s.version, s.name, s.output_unit, s.methodology_id, m.version AS methodology_version, s.currency_code, s.created_by, s.created_at \
         FROM cost_structures s JOIN business_methodologies m ON m.company_id = s.company_id AND m.id = s.methodology_id \
         WHERE s.company_id = $1 AND s.id = $2",
    )
    .bind(company_id)
    .bind(structure_id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(cost_structure_value(row))))
}

#[derive(Debug, Deserialize)]
struct CostRunInput {
    output_quantity: String,
    effective_date: NaiveDate,
}

#[derive(Debug, FromRow)]
struct CostRunRow {
    id: Uuid,
    structure_id: Uuid,
    methodology_id: Uuid,
    structure_version: String,
    methodology_version: String,
    effective_date: NaiveDate,
    output_quantity: Decimal,
    total_cost: Decimal,
    unit_cost: Decimal,
    currency_code: String,
    components: Value,
    generated_by: Uuid,
    generated_at: DateTime<Utc>,
}

fn cost_run_value(row: CostRunRow) -> Value {
    json!({
        "id": row.id,
        "structure_id": row.structure_id,
        "methodology_id": row.methodology_id,
        "structure_version": row.structure_version,
        "methodology_version": row.methodology_version,
        "effective_date": row.effective_date,
        "output_quantity": decimal_string(row.output_quantity),
        "total_cost": decimal_string(row.total_cost),
        "unit_cost": decimal_string(row.unit_cost),
        "currency_code": row.currency_code.trim(),
        "components": row.components,
        "generated_by": row.generated_by,
        "generated_at": row.generated_at,
    })
}

async fn list_cost_runs(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, structure_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Vec<Value>>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.costing.view")
        .await?;
    let rows = sqlx::query_as::<_, CostRunRow>(
        "SELECT id, structure_id, methodology_id, structure_version, methodology_version, effective_date, output_quantity, total_cost, unit_cost, currency_code, components, generated_by, generated_at \
         FROM cost_calculation_runs WHERE company_id = $1 AND structure_id = $2 ORDER BY effective_date DESC, generated_at DESC",
    )
    .bind(company_id)
    .bind(structure_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(cost_run_value).collect()))
}

async fn create_cost_run(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, structure_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<CostRunInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.costing.calculate",
    )
    .await?;
    let output_quantity = parse_decimal(&input.output_quantity, false)?;
    let structure = sqlx::query_as::<_, (Uuid, String, String, String, String, String, NaiveDate, Option<NaiveDate>, String, Value)>(
        "SELECT s.methodology_id, s.version, s.currency_code, m.version, m.method, m.status, m.effective_from, m.effective_to, s.output_unit, m.parameters \
         FROM cost_structures s JOIN business_methodologies m ON m.company_id = s.company_id AND m.id = s.methodology_id \
         WHERE s.company_id = $1 AND s.id = $2 AND m.module = 'costing'",
    )
    .bind(company_id)
    .bind(structure_id)
    .fetch_optional(state.pool())
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if structure.4 != "component_sum"
        || structure.5 != "approved"
        || structure.6 > input.effective_date
        || structure.7.is_some_and(|end| end < input.effective_date)
    {
        return Err(ApiError::Conflict);
    }
    let components = sqlx::query_as::<_, (String, String, String, Decimal, Decimal, Decimal)>(
        "SELECT code, description, component_type, quantity, unit_amount, allocation_basis \
         FROM cost_structure_components WHERE company_id = $1 AND structure_id = $2 ORDER BY line_number",
    )
    .bind(company_id)
    .bind(structure_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    if components.is_empty() {
        return Err(ApiError::Conflict);
    }
    let mut component_snapshots = Vec::with_capacity(components.len());
    let mut total_cost = Decimal::ZERO;
    for (code, description, component_type, quantity, unit_amount, allocation_basis) in components {
        let extended = quantity
            .checked_mul(unit_amount)
            .and_then(|amount| amount.checked_mul(allocation_basis))
            .ok_or(ApiError::Validation(
                "A cost component exceeds supported bounds.",
            ))?;
        if extended.normalize().scale() > MAX_DECIMAL_SCALE {
            return Err(ApiError::Validation(
                "A cost component cannot be represented exactly at the supported scale.",
            ));
        }
        total_cost = total_cost
            .checked_add(extended)
            .ok_or(ApiError::Validation(
                "The total cost exceeds supported bounds.",
            ))?;
        if total_cost.normalize().scale() > MAX_DECIMAL_SCALE {
            return Err(ApiError::Validation(
                "The total cost cannot be represented exactly at the supported scale.",
            ));
        }
        component_snapshots.push(json!({
            "code": code,
            "description": description,
            "component_type": component_type,
            "quantity": decimal_string(quantity),
            "unit_amount": decimal_string(unit_amount),
            "allocation_basis": decimal_string(allocation_basis),
            "extended_amount": decimal_string(extended),
        }));
    }
    let unit_cost = exact_quotient(total_cost, output_quantity)?;

    let id = Uuid::new_v4();
    let components_json = Value::Array(component_snapshots);
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query(
        "INSERT INTO cost_calculation_runs (id, company_id, structure_id, methodology_id, structure_version, methodology_version, effective_date, output_quantity, total_cost, unit_cost, currency_code, components, generated_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(id)
    .bind(company_id)
    .bind(structure_id)
    .bind(structure.0)
    .bind(&structure.1)
    .bind(&structure.3)
    .bind(input.effective_date)
    .bind(output_quantity)
    .bind(total_cost)
    .bind(unit_cost)
    .bind(&structure.2)
    .bind(components_json)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "cost_calculation.generated",
        "cost_calculation_run",
        Some(id.to_string()),
        json!({"structure_id": structure_id, "structure_version": structure.1, "methodology_version": structure.3, "effective_date": input.effective_date}),
    )
    .await
    .map_err(database_error)?;
    let row = sqlx::query_as::<_, CostRunRow>(
        "SELECT id, structure_id, methodology_id, structure_version, methodology_version, effective_date, output_quantity, total_cost, unit_cost, currency_code, components, generated_by, generated_at \
         FROM cost_calculation_runs WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(cost_run_value(row))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_line_schedule_distributes_eighth_decimal_units_without_loss() {
        let available = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        let through = NaiveDate::from_ymd_opt(2026, 3, 31).unwrap();
        let (periods, total) = depreciation_periods(
            Decimal::new(1, 0),
            Decimal::new(0, 0),
            3,
            available,
            through,
            &[],
        )
        .unwrap();

        assert_eq!(periods.len(), 3);
        assert_eq!(total, Decimal::ONE);
        assert_eq!(periods[0]["depreciation_amount"], "0.33333334");
        assert_eq!(periods[1]["depreciation_amount"], "0.33333333");
        assert_eq!(periods[2]["depreciation_amount"], "0.33333333");
        assert_eq!(periods[2]["net_book_value"], "0");
    }

    #[test]
    fn asset_improvements_are_depreciated_from_their_effective_month() {
        let available = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let through = NaiveDate::from_ymd_opt(2026, 3, 31).unwrap();
        let movement = AssetMovementRow {
            id: Uuid::new_v4(),
            effective_date: NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            amount: Decimal::new(120, 0),
            source_reference: "synthetic-improvement".to_owned(),
            description: "Synthetic improvement".to_owned(),
        };
        let (periods, total) = depreciation_periods(
            Decimal::new(1200, 0),
            Decimal::new(200, 0),
            10,
            available,
            through,
            &[movement],
        )
        .unwrap();

        assert_eq!(decimal_string(total), "326.66666668");
        assert_eq!(periods[0]["depreciation_amount"], "100");
        assert_eq!(periods[1]["depreciation_amount"], "113.33333334");
        assert_eq!(periods[2]["net_book_value"], "993.33333332");
    }

    #[test]
    fn rejects_non_terminating_cost_unit_division_instead_of_rounding() {
        let total_cost = Decimal::new(1, 0);
        let output_quantity = Decimal::new(3, 0);
        assert!(exact_quotient(total_cost, output_quantity).is_err());
        assert_eq!(
            exact_quotient(Decimal::new(160, 0), Decimal::new(2, 0)).unwrap(),
            Decimal::new(80, 0)
        );
    }
}
