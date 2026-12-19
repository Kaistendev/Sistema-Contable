use std::{collections::BTreeMap, str::FromStr};

use axum::{
    Json, Router,
    extract::{Extension, Path, Query, State},
    routing::{get, post},
};
use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    ApiState,
    auth::AuthPrincipal,
    error::ApiError,
    platform::{database_error, require_company_permission, write_audit_event},
};

const MAX_SCALE: u32 = 8;

pub fn routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/api/v1/companies/{company_id}/third-parties",
            get(list_third_parties).post(create_third_party),
        )
        .route(
            "/api/v1/companies/{company_id}/tax-rules",
            get(list_tax_rules).post(create_tax_rule),
        )
        .route(
            "/api/v1/companies/{company_id}/tax-rules/{rule_id}/approve",
            post(approve_tax_rule),
        )
        .route(
            "/api/v1/companies/{company_id}/commercial-documents",
            get(list_documents).post(create_document),
        )
        .route(
            "/api/v1/companies/{company_id}/commercial-documents/{document_id}",
            get(get_document),
        )
        .route(
            "/api/v1/companies/{company_id}/commercial-documents/{document_id}/submit",
            post(submit_document),
        )
        .route(
            "/api/v1/companies/{company_id}/commercial-documents/{document_id}/approve",
            post(approve_document),
        )
        .route(
            "/api/v1/companies/{company_id}/commercial-documents/{document_id}/post",
            post(post_document),
        )
        .route(
            "/api/v1/companies/{company_id}/purchase-book",
            get(purchase_book),
        )
        .route("/api/v1/companies/{company_id}/sales-book", get(sales_book))
}

#[derive(Debug, Deserialize)]
struct CreateThirdPartyRequest {
    identification_type: String,
    identification_number: String,
    display_name: String,
    email: Option<String>,
    phone: Option<String>,
    address: Option<String>,
    payment_terms_days: i32,
    roles: Vec<String>,
}

#[derive(Debug, Serialize, FromRow)]
struct ThirdPartyResponse {
    id: Uuid,
    identification_type: String,
    identification_number: String,
    display_name: String,
    email: Option<String>,
    phone: Option<String>,
    address: Option<String>,
    payment_terms_days: i32,
    status: String,
    roles: Value,
}

#[derive(Debug, Deserialize, Serialize)]
struct CreateTaxRuleRequest {
    code: String,
    name: String,
    rule_type: String,
    operation_type: String,
    rate: String,
    effective_from: NaiveDate,
    effective_to: Option<NaiveDate>,
    source_reference: Option<String>,
    source_version: Option<String>,
    published_on: Option<NaiveDate>,
    liability_account_id: Option<Uuid>,
    recoverable_account_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct ApproveTaxRuleRequest {
    approval_note: String,
}

#[derive(Debug, Serialize, FromRow)]
struct TaxRuleResponse {
    id: Uuid,
    code: String,
    version: i32,
    name: String,
    rule_type: String,
    operation_type: String,
    rate: String,
    effective_from: NaiveDate,
    effective_to: Option<NaiveDate>,
    source_reference: String,
    source_version: String,
    published_on: Option<NaiveDate>,
    liability_account_id: Option<Uuid>,
    recoverable_account_id: Option<Uuid>,
    status: String,
    approval_note: Option<String>,
    approved_by: Option<Uuid>,
    approved_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Deserialize, Serialize)]
struct CreateCommercialDocumentRequest {
    idempotency_key: String,
    document_type: String,
    document_number: String,
    third_party_id: Uuid,
    control_account_id: Uuid,
    related_document_id: Option<Uuid>,
    period_id: Uuid,
    issued_on: NaiveDate,
    received_on: Option<NaiveDate>,
    due_on: Option<NaiveDate>,
    accounting_date: NaiveDate,
    currency_code: String,
    exchange_rate: String,
    description: String,
    lines: Vec<CreateCommercialDocumentLineRequest>,
}

#[derive(Debug, Deserialize, Serialize)]
struct CreateCommercialDocumentLineRequest {
    description: String,
    quantity: String,
    unit_price: String,
    discount: String,
    account_id: Uuid,
    tax_rule_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct PostDocumentRequest {
    idempotency_key: String,
}

#[derive(Debug, Deserialize)]
struct BookFilters {
    from: NaiveDate,
    to: NaiveDate,
}

#[derive(Debug, Serialize, FromRow)]
struct CommercialDocumentResponse {
    id: Uuid,
    document_type: String,
    sequence_number: i64,
    document_number: String,
    third_party_id: Uuid,
    control_account_id: Uuid,
    related_document_id: Option<Uuid>,
    period_id: Uuid,
    issued_on: NaiveDate,
    received_on: Option<NaiveDate>,
    due_on: Option<NaiveDate>,
    accounting_date: NaiveDate,
    currency_code: String,
    exchange_rate: String,
    description: String,
    subtotal: String,
    tax_total: String,
    withholding_total: String,
    total: String,
    tax_details: Value,
    status: String,
    journal_entry_id: Option<Uuid>,
    created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, FromRow)]
struct TaxRuleForLine {
    id: Uuid,
    code: String,
    version: i32,
    rule_type: String,
    operation_type: String,
    rate: Decimal,
    effective_from: NaiveDate,
    effective_to: Option<NaiveDate>,
    source_reference: String,
    source_version: String,
    liability_account_id: Option<Uuid>,
    recoverable_account_id: Option<Uuid>,
    status: String,
}

#[derive(Debug)]
struct PreparedLine {
    description: String,
    quantity: Decimal,
    unit_price: Decimal,
    discount: Decimal,
    net_amount: Decimal,
    tax_amount: Decimal,
    withholding_amount: Decimal,
    account_id: Uuid,
    tax_rule: Option<TaxRuleForLine>,
}

#[derive(Debug, FromRow)]
struct DocumentRow {
    id: Uuid,
    company_id: Uuid,
    document_type: String,
    document_number: String,
    control_account_id: Uuid,
    related_document_id: Option<Uuid>,
    period_id: Uuid,
    accounting_date: NaiveDate,
    exchange_rate: String,
    total: String,
    status: String,
    posting_idempotency_key: Option<String>,
}

#[derive(Debug, FromRow)]
struct PostingLine {
    description: String,
    net_amount: Decimal,
    tax_amount: Decimal,
    withholding_amount: Decimal,
    account_id: Uuid,
    tax_rule_type: Option<String>,
    liability_account_id: Option<Uuid>,
    recoverable_account_id: Option<Uuid>,
}

#[derive(Debug, Serialize, FromRow)]
struct BookRow {
    document_id: Uuid,
    sequence_number: i64,
    document_number: String,
    document_type: String,
    third_party_id: Uuid,
    issued_on: NaiveDate,
    accounting_date: NaiveDate,
    currency_code: String,
    subtotal: String,
    tax_total: String,
    withholding_total: String,
    total: String,
    tax_details: Value,
    journal_entry_id: Option<Uuid>,
}

async fn create_third_party(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(request): Json<CreateThirdPartyRequest>,
) -> Result<(axum::http::StatusCode, Json<ThirdPartyResponse>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.commercial_documents.manage",
    )
    .await?;
    let identification_type = validate_text(&request.identification_type, 30)?;
    let identification_number = validate_text(&request.identification_number, 50)?;
    let display_name = validate_text(&request.display_name, 200)?;
    let email = request
        .email
        .map(|value| validate_text(&value, 254))
        .transpose()?;
    let phone = request
        .phone
        .map(|value| validate_text(&value, 50))
        .transpose()?;
    let address = request
        .address
        .map(|value| validate_text(&value, 1000))
        .transpose()?;
    if request.payment_terms_days < 0 || request.payment_terms_days > 3650 {
        return Err(ApiError::Validation("Payment terms are invalid."));
    }
    let mut roles = request.roles;
    roles.sort();
    roles.dedup();
    if roles.is_empty()
        || roles
            .iter()
            .any(|role| !matches!(role.as_str(), "customer" | "supplier"))
    {
        return Err(ApiError::Validation("Third-party roles are invalid."));
    }

    let id = Uuid::new_v4();
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query(
        "INSERT INTO third_parties \
         (id, company_id, identification_type, identification_number, display_name, email, phone, address, payment_terms_days) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(company_id)
    .bind(identification_type)
    .bind(identification_number)
    .bind(display_name)
    .bind(email)
    .bind(phone)
    .bind(address)
    .bind(request.payment_terms_days)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    for role in &roles {
        sqlx::query(
            "INSERT INTO third_party_roles (company_id, third_party_id, role) VALUES ($1, $2, $3)",
        )
        .bind(company_id)
        .bind(id)
        .bind(role)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    }
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "third_party.created",
        "third_party",
        Some(id.to_string()),
        json!({"roles": roles}),
    )
    .await
    .map_err(database_error)?;
    let response = fetch_third_party(&mut transaction, company_id, id)
        .await?
        .ok_or(ApiError::Internal)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((axum::http::StatusCode::CREATED, Json(response)))
}

async fn list_third_parties(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<ThirdPartyResponse>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.commercial_documents.view",
    )
    .await?;
    let rows = sqlx::query_as::<_, ThirdPartyResponse>(
        "SELECT tp.id, tp.identification_type, tp.identification_number, tp.display_name, \
                tp.email, tp.phone, tp.address, tp.payment_terms_days, tp.status, \
                coalesce(jsonb_agg(r.role ORDER BY r.role) FILTER (WHERE r.role IS NOT NULL), '[]'::jsonb) AS roles \
         FROM third_parties tp LEFT JOIN third_party_roles r \
           ON r.company_id = tp.company_id AND r.third_party_id = tp.id \
         WHERE tp.company_id = $1 GROUP BY tp.id ORDER BY tp.display_name, tp.id",
    )
    .bind(company_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows))
}

async fn fetch_third_party(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<ThirdPartyResponse>, ApiError> {
    sqlx::query_as::<_, ThirdPartyResponse>(
        "SELECT tp.id, tp.identification_type, tp.identification_number, tp.display_name, \
                tp.email, tp.phone, tp.address, tp.payment_terms_days, tp.status, \
                coalesce(jsonb_agg(r.role ORDER BY r.role) FILTER (WHERE r.role IS NOT NULL), '[]'::jsonb) AS roles \
         FROM third_parties tp LEFT JOIN third_party_roles r \
           ON r.company_id = tp.company_id AND r.third_party_id = tp.id \
         WHERE tp.company_id = $1 AND tp.id = $2 GROUP BY tp.id",
    )
    .bind(company_id)
    .bind(id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)
}

async fn create_tax_rule(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(request): Json<CreateTaxRuleRequest>,
) -> Result<(axum::http::StatusCode, Json<TaxRuleResponse>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.tax_rules.manage",
    )
    .await?;
    let code = validate_code(&request.code)?;
    let name = validate_text(&request.name, 200)?;
    let source_reference = validate_text(
        request
            .source_reference
            .as_deref()
            .ok_or(ApiError::Validation(
                "Tax rules require a source reference.",
            ))?,
        1000,
    )?;
    let source_version = validate_text(
        request
            .source_version
            .as_deref()
            .ok_or(ApiError::Validation("Tax rules require a source version."))?,
        100,
    )?;
    let rate = parse_decimal(&request.rate)?;
    if rate > Decimal::ONE
        || !matches!(request.rule_type.as_str(), "tax" | "retention")
        || !matches!(
            request.operation_type.as_str(),
            "purchase" | "sale" | "both"
        )
        || request
            .effective_to
            .is_some_and(|end| end < request.effective_from)
    {
        return Err(ApiError::Validation("Tax rule parameters are invalid."));
    }
    for account_id in [request.liability_account_id, request.recoverable_account_id]
        .into_iter()
        .flatten()
    {
        ensure_company_account(state.pool(), company_id, account_id).await?;
    }

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let lock_key = format!("{company_id}:{code}");
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(lock_key)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    let version = sqlx::query_scalar::<_, i32>(
        "SELECT coalesce(max(version), 0) + 1 FROM tax_rules WHERE company_id = $1 AND code = $2",
    )
    .bind(company_id)
    .bind(&code)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO tax_rules \
         (id, company_id, code, version, name, rule_type, operation_type, rate, effective_from, effective_to, \
          source_reference, source_version, published_on, liability_account_id, recoverable_account_id, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
    )
    .bind(id)
    .bind(company_id)
    .bind(&code)
    .bind(version)
    .bind(name)
    .bind(&request.rule_type)
    .bind(&request.operation_type)
    .bind(rate)
    .bind(request.effective_from)
    .bind(request.effective_to)
    .bind(source_reference)
    .bind(source_version)
    .bind(request.published_on)
    .bind(request.liability_account_id)
    .bind(request.recoverable_account_id)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "tax_rule.created",
        "tax_rule",
        Some(id.to_string()),
        json!({"code": code, "version": version, "status": "pending_approval"}),
    )
    .await
    .map_err(database_error)?;
    let response = fetch_tax_rule(&mut transaction, company_id, id)
        .await?
        .ok_or(ApiError::Internal)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((axum::http::StatusCode::CREATED, Json(response)))
}

async fn list_tax_rules(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<TaxRuleResponse>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.tax_rules.view",
    )
    .await?;
    let rows = sqlx::query_as::<_, TaxRuleResponse>(
        "SELECT id, code, version, name, rule_type, operation_type, rate::text AS rate, \
                effective_from, effective_to, source_reference, source_version, published_on, \
                liability_account_id, recoverable_account_id, status, approval_note, approved_by, approved_at \
         FROM tax_rules WHERE company_id = $1 ORDER BY code, version DESC",
    )
    .bind(company_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows))
}

async fn approve_tax_rule(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, rule_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<ApproveTaxRuleRequest>,
) -> Result<Json<TaxRuleResponse>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.tax_rules.approve",
    )
    .await?;
    let approval_note = validate_text(&request.approval_note, 1000)?;
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let rule = sqlx::query_as::<_, TaxRuleForLine>(
        "SELECT id, code, version, rule_type, operation_type, rate, effective_from, effective_to, \
                source_reference, source_version, liability_account_id, recoverable_account_id, status \
         FROM tax_rules WHERE company_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(company_id)
    .bind(rule_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if rule.status != "pending_approval" {
        return Err(ApiError::Conflict);
    }
    let (purchase_account, sale_account) = if rule.rule_type == "tax" {
        (rule.recoverable_account_id, rule.liability_account_id)
    } else {
        (rule.liability_account_id, rule.recoverable_account_id)
    };
    if (rule.operation_type != "sale" && purchase_account.is_none())
        || (rule.operation_type != "purchase" && sale_account.is_none())
    {
        return Err(ApiError::Validation(
            "Tax rules need the control accounts required for their operation types.",
        ));
    }
    sqlx::query(
        "UPDATE tax_rules SET status = 'approved', approval_note = $3, approved_by = $4, approved_at = now() \
         WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(rule_id)
    .bind(&approval_note)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "tax_rule.approved",
        "tax_rule",
        Some(rule_id.to_string()),
        json!({"code": rule.code, "version": rule.version, "approval_note": approval_note}),
    )
    .await
    .map_err(database_error)?;
    let response = fetch_tax_rule(&mut transaction, company_id, rule_id)
        .await?
        .ok_or(ApiError::Internal)?;
    transaction.commit().await.map_err(database_error)?;
    Ok(Json(response))
}

async fn fetch_tax_rule(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    rule_id: Uuid,
) -> Result<Option<TaxRuleResponse>, ApiError> {
    sqlx::query_as::<_, TaxRuleResponse>(
        "SELECT id, code, version, name, rule_type, operation_type, rate::text AS rate, \
                effective_from, effective_to, source_reference, source_version, published_on, \
                liability_account_id, recoverable_account_id, status, approval_note, approved_by, approved_at \
         FROM tax_rules WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(rule_id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)
}

async fn create_document(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(request): Json<CreateCommercialDocumentRequest>,
) -> Result<(axum::http::StatusCode, Json<CommercialDocumentResponse>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.commercial_documents.manage",
    )
    .await?;
    let idempotency_key = validate_idempotency_key(&request.idempotency_key)?;
    let payload_hash = hash_json(&request)?;
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    if let Some(existing) = find_idempotent_document(
        &mut transaction,
        company_id,
        &idempotency_key,
        &payload_hash,
    )
    .await?
    {
        transaction.commit().await.map_err(database_error)?;
        return Ok((axum::http::StatusCode::OK, Json(existing)));
    }

    let kind = DocumentKind::parse(&request.document_type)?;
    let document_number = validate_text(&request.document_number, 100)?;
    let description = validate_text(&request.description, 500)?;
    let currency_code = validate_currency_code(&request.currency_code)?;
    let exchange_rate = parse_decimal(&request.exchange_rate)?;
    if exchange_rate <= Decimal::ZERO || request.lines.is_empty() || request.lines.len() > 200 {
        return Err(ApiError::Validation(
            "Commercial document values are invalid.",
        ));
    }
    ensure_open_period(
        &mut transaction,
        company_id,
        request.period_id,
        request.accounting_date,
    )
    .await?;
    ensure_third_party_role(
        &mut transaction,
        company_id,
        request.third_party_id,
        kind.operation(),
    )
    .await?;
    ensure_control_account(
        &mut transaction,
        company_id,
        request.control_account_id,
        kind.operation(),
    )
    .await?;
    let functional_currency =
        ensure_company_currency(&mut transaction, company_id, &currency_code).await?;
    if currency_code == functional_currency && exchange_rate != Decimal::ONE {
        return Err(ApiError::Validation(
            "Functional-currency documents must use an exchange rate of 1.",
        ));
    }
    ensure_related_document(
        &mut transaction,
        company_id,
        request.related_document_id,
        request.third_party_id,
        request.control_account_id,
        kind,
    )
    .await?;

    let mut lines = Vec::with_capacity(request.lines.len());
    let mut subtotal = Decimal::ZERO;
    let mut tax_total = Decimal::ZERO;
    let mut withholding_total = Decimal::ZERO;
    let mut tax_details = Vec::new();
    for line in request.lines {
        let line = prepare_line(
            &mut transaction,
            company_id,
            kind.operation(),
            request.accounting_date,
            line,
        )
        .await?;
        subtotal = checked_sum(subtotal, line.net_amount)?;
        tax_total = checked_sum(tax_total, line.tax_amount)?;
        withholding_total = checked_sum(withholding_total, line.withholding_amount)?;
        if let Some(rule) = &line.tax_rule {
            tax_details.push(json!({
                "code": rule.code,
                "version": rule.version,
                "rule_type": rule.rule_type,
                "rate": decimal_string(rule.rate),
                "base": decimal_string(line.net_amount),
                "amount": decimal_string(if rule.rule_type == "tax" { line.tax_amount } else { line.withholding_amount }),
                "source_reference": rule.source_reference,
                "source_version": rule.source_version
            }));
        }
        lines.push(line);
    }
    let total = subtotal
        .checked_add(tax_total)
        .and_then(|value| value.checked_sub(withholding_total))
        .ok_or(ApiError::Validation(
            "Commercial document total is invalid.",
        ))?;
    validate_amount(total)?;
    if subtotal <= Decimal::ZERO || total <= Decimal::ZERO {
        return Err(ApiError::Validation(
            "Commercial documents must have a positive total.",
        ));
    }

    let sequence_number = sqlx::query_scalar::<_, i64>(
        "INSERT INTO commercial_document_sequences (company_id, document_type, sequence_year, next_value) \
         VALUES ($1, $2, $3, 2) \
         ON CONFLICT (company_id, document_type, sequence_year) \
         DO UPDATE SET next_value = commercial_document_sequences.next_value + 1 \
         RETURNING next_value - 1",
    )
    .bind(company_id)
    .bind(kind.as_str())
    .bind(request.accounting_date.year())
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    let document_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO commercial_documents \
         (id, company_id, third_party_id, control_account_id, accounting_period_id, document_type, sequence_number, \
          document_number, related_document_id, idempotency_key, payload_hash, issued_on, received_on, due_on, \
          accounting_date, currency_code, exchange_rate, description, subtotal, tax_total, withholding_total, total, tax_details, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24)",
    )
    .bind(document_id)
    .bind(company_id)
    .bind(request.third_party_id)
    .bind(request.control_account_id)
    .bind(request.period_id)
    .bind(kind.as_str())
    .bind(sequence_number)
    .bind(&document_number)
    .bind(request.related_document_id)
    .bind(&idempotency_key)
    .bind(&payload_hash)
    .bind(request.issued_on)
    .bind(request.received_on)
    .bind(request.due_on)
    .bind(request.accounting_date)
    .bind(currency_code)
    .bind(exchange_rate)
    .bind(description)
    .bind(subtotal)
    .bind(tax_total)
    .bind(withholding_total)
    .bind(total)
    .bind(Value::Array(tax_details))
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    for (index, line) in lines.iter().enumerate() {
        let tax_rule = line.tax_rule.as_ref();
        sqlx::query(
            "INSERT INTO commercial_document_lines \
             (id, company_id, document_id, line_number, description, quantity, unit_price, discount, net_amount, tax_amount, \
              withholding_amount, account_id, tax_rule_id, tax_rule_version, tax_rule_type, tax_rate, tax_source_reference, tax_source_version) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)",
        )
        .bind(Uuid::new_v4())
        .bind(company_id)
        .bind(document_id)
        .bind(i32::try_from(index + 1).map_err(|_| ApiError::Internal)?)
        .bind(&line.description)
        .bind(line.quantity)
        .bind(line.unit_price)
        .bind(line.discount)
        .bind(line.net_amount)
        .bind(line.tax_amount)
        .bind(line.withholding_amount)
        .bind(line.account_id)
        .bind(tax_rule.map(|rule| rule.id))
        .bind(tax_rule.map(|rule| rule.version))
        .bind(tax_rule.map(|rule| rule.rule_type.as_str()))
        .bind(tax_rule.map(|rule| rule.rate))
        .bind(tax_rule.map(|rule| rule.source_reference.as_str()))
        .bind(tax_rule.map(|rule| rule.source_version.as_str()))
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    }
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "commercial_document.created",
        "commercial_document",
        Some(document_id.to_string()),
        json!({"type": kind.as_str(), "number": document_number, "sequence_number": sequence_number}),
    )
    .await
    .map_err(database_error)?;
    let response = fetch_document(&mut transaction, company_id, document_id)
        .await?
        .ok_or(ApiError::Internal)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((axum::http::StatusCode::CREATED, Json(response)))
}

async fn list_documents(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<CommercialDocumentResponse>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.commercial_documents.view",
    )
    .await?;
    let rows = sqlx::query_as::<_, CommercialDocumentResponse>(
        "SELECT id, document_type, sequence_number, document_number, third_party_id, control_account_id, \
                related_document_id, accounting_period_id AS period_id, issued_on, received_on, due_on, accounting_date, \
                currency_code::text AS currency_code, exchange_rate::text AS exchange_rate, description, \
                subtotal::text AS subtotal, tax_total::text AS tax_total, withholding_total::text AS withholding_total, \
                total::text AS total, tax_details, status, journal_entry_id, created_at \
         FROM commercial_documents WHERE company_id = $1 ORDER BY accounting_date, sequence_number",
    )
    .bind(company_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows))
}

async fn get_document(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, document_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<CommercialDocumentResponse>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.commercial_documents.view",
    )
    .await?;
    let row = sqlx::query_as::<_, CommercialDocumentResponse>(
        "SELECT id, document_type, sequence_number, document_number, third_party_id, control_account_id, \
                related_document_id, accounting_period_id AS period_id, issued_on, received_on, due_on, accounting_date, \
                currency_code::text AS currency_code, exchange_rate::text AS exchange_rate, description, \
                subtotal::text AS subtotal, tax_total::text AS tax_total, withholding_total::text AS withholding_total, \
                total::text AS total, tax_details, status, journal_entry_id, created_at \
         FROM commercial_documents WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(document_id)
    .fetch_optional(state.pool())
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn submit_document(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, document_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<CommercialDocumentResponse>, ApiError> {
    transition_document(
        &state,
        &principal,
        company_id,
        document_id,
        "company.commercial_documents.manage",
        "draft",
        "pending_approval",
        "commercial_document.submitted",
    )
    .await
}

async fn approve_document(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, document_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<CommercialDocumentResponse>, ApiError> {
    transition_document(
        &state,
        &principal,
        company_id,
        document_id,
        "company.commercial_documents.approve",
        "pending_approval",
        "approved",
        "commercial_document.approved",
    )
    .await
}

async fn transition_document(
    state: &ApiState,
    principal: &AuthPrincipal,
    company_id: Uuid,
    document_id: Uuid,
    permission: &str,
    expected: &str,
    next: &str,
    action: &str,
) -> Result<Json<CommercialDocumentResponse>, ApiError> {
    require_company_permission(state.pool(), principal, company_id, permission).await?;
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let current = sqlx::query_scalar::<_, String>(
        "SELECT status FROM commercial_documents WHERE company_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(company_id)
    .bind(document_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if current == next {
        let response = fetch_document(&mut transaction, company_id, document_id)
            .await?
            .ok_or(ApiError::Internal)?;
        transaction.commit().await.map_err(database_error)?;
        return Ok(Json(response));
    }
    if current != expected {
        return Err(ApiError::Conflict);
    }
    match next {
        "pending_approval" => {
            sqlx::query(
                "UPDATE commercial_documents SET status = 'pending_approval', submitted_by = $3, submitted_at = now() \
                 WHERE company_id = $1 AND id = $2",
            )
            .bind(company_id)
            .bind(document_id)
            .bind(principal.user_id)
            .execute(&mut *transaction)
            .await
            .map_err(database_error)?;
        }
        "approved" => {
            sqlx::query(
                "UPDATE commercial_documents SET status = 'approved', approved_by = $3, approved_at = now() \
                 WHERE company_id = $1 AND id = $2",
            )
            .bind(company_id)
            .bind(document_id)
            .bind(principal.user_id)
            .execute(&mut *transaction)
            .await
            .map_err(database_error)?;
        }
        _ => return Err(ApiError::Internal),
    }
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        action,
        "commercial_document",
        Some(document_id.to_string()),
        json!({"from": expected, "to": next}),
    )
    .await
    .map_err(database_error)?;
    let response = fetch_document(&mut transaction, company_id, document_id)
        .await?
        .ok_or(ApiError::Internal)?;
    transaction.commit().await.map_err(database_error)?;
    Ok(Json(response))
}

async fn post_document(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, document_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<PostDocumentRequest>,
) -> Result<(axum::http::StatusCode, Json<CommercialDocumentResponse>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.commercial_documents.manage",
    )
    .await?;
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.journal_entries.manage",
    )
    .await?;
    let idempotency_key = validate_idempotency_key(&request.idempotency_key)?;
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let document = sqlx::query_as::<_, DocumentRow>(
        "SELECT id, company_id, document_type, document_number, control_account_id, related_document_id, \
                accounting_period_id AS period_id, accounting_date, exchange_rate::text AS exchange_rate, \
                total::text AS total, status, posting_idempotency_key \
         FROM commercial_documents WHERE company_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(company_id)
    .bind(document_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if document.status == "posted" {
        if document.posting_idempotency_key.as_deref() != Some(&idempotency_key) {
            return Err(ApiError::Conflict);
        }
        let response = fetch_document(&mut transaction, company_id, document_id)
            .await?
            .ok_or(ApiError::Internal)?;
        transaction.commit().await.map_err(database_error)?;
        return Ok((axum::http::StatusCode::OK, Json(response)));
    }
    if document.status != "approved" {
        return Err(ApiError::Conflict);
    }
    ensure_open_period(
        &mut transaction,
        company_id,
        document.period_id,
        document.accounting_date,
    )
    .await?;
    let kind = DocumentKind::parse(&document.document_type)?;
    let posting_lines = sqlx::query_as::<_, PostingLine>(
        "SELECT l.description, l.net_amount, l.tax_amount, l.withholding_amount, l.account_id, \
                l.tax_rule_type, r.liability_account_id, r.recoverable_account_id \
         FROM commercial_document_lines l LEFT JOIN tax_rules r \
           ON r.company_id = l.company_id AND r.id = l.tax_rule_id \
         WHERE l.company_id = $1 AND l.document_id = $2 ORDER BY l.line_number",
    )
    .bind(company_id)
    .bind(document_id)
    .fetch_all(&mut *transaction)
    .await
    .map_err(database_error)?;
    let journal_lines = prepare_journal_lines(&document, kind, &posting_lines)?;
    let journal_id = Uuid::new_v4();
    let payload_hash = Sha256::digest(format!("{}:{idempotency_key}", document.id)).to_vec();
    sqlx::query(
        "INSERT INTO journal_entries \
         (id, organization_id, company_id, accounting_period_id, entry_date, reference, description, idempotency_key, payload_hash, source_document_id, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(journal_id)
    .bind(principal.organization_id)
    .bind(company_id)
    .bind(document.period_id)
    .bind(document.accounting_date)
    .bind(Some(document.document_number.as_str()))
    .bind(format!("{} {}", kind.label(), document.document_number))
    .bind(&idempotency_key)
    .bind(&payload_hash)
    .bind(document_id)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    for (index, line) in journal_lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO journal_entry_lines (id, company_id, journal_entry_id, account_id, line_number, description, debit, credit) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(company_id)
        .bind(journal_id)
        .bind(line.account_id)
        .bind(i32::try_from(index + 1).map_err(|_| ApiError::Internal)?)
        .bind(&line.description)
        .bind(line.debit)
        .bind(line.credit)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    }
    sqlx::query(
        "UPDATE journal_entries SET status = 'posted', posted_by = $3, posted_at = now() WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(journal_id)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    update_document_balance(&mut transaction, &document, kind).await?;
    sqlx::query(
        "UPDATE commercial_documents SET status = 'posted', journal_entry_id = $3, posting_idempotency_key = $4, posted_at = now() \
         WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(document_id)
    .bind(journal_id)
    .bind(&idempotency_key)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "commercial_document.posted",
        "commercial_document",
        Some(document_id.to_string()),
        json!({"journal_entry_id": journal_id, "total": document.total}),
    )
    .await
    .map_err(database_error)?;
    let response = fetch_document(&mut transaction, company_id, document_id)
        .await?
        .ok_or(ApiError::Internal)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((axum::http::StatusCode::OK, Json(response)))
}

async fn update_document_balance(
    transaction: &mut Transaction<'_, Postgres>,
    document: &DocumentRow,
    kind: DocumentKind,
) -> Result<(), ApiError> {
    let total = parse_decimal(&document.total)?;
    let direction = if kind.operation() == "purchase" {
        "payable"
    } else {
        "receivable"
    };
    if kind.is_credit_note() {
        let related_id = document.related_document_id.ok_or(ApiError::Internal)?;
        let current_balance = sqlx::query_scalar::<_, Decimal>(
            "SELECT balance FROM commercial_document_balances WHERE company_id = $1 AND document_id = $2 FOR UPDATE",
        )
        .bind(document.company_id)
        .bind(related_id)
        .fetch_optional(&mut **transaction)
        .await
        .map_err(database_error)?
        .ok_or(ApiError::Conflict)?;
        if total > current_balance {
            return Err(ApiError::Conflict);
        }
        let remaining = current_balance - total;
        sqlx::query(
            "UPDATE commercial_document_balances SET balance = $3, status = $4 \
             WHERE company_id = $1 AND document_id = $2",
        )
        .bind(document.company_id)
        .bind(related_id)
        .bind(remaining)
        .bind(if remaining.is_zero() {
            "settled"
        } else {
            "partial"
        })
        .execute(&mut **transaction)
        .await
        .map_err(database_error)?;
        sqlx::query(
            "INSERT INTO commercial_document_balances (company_id, document_id, direction, original_amount, balance, status) \
             VALUES ($1, $2, $3, $4, 0, 'settled')",
        )
        .bind(document.company_id)
        .bind(document.id)
        .bind(direction)
        .bind(total)
        .execute(&mut **transaction)
        .await
        .map_err(database_error)?;
    } else {
        sqlx::query(
            "INSERT INTO commercial_document_balances (company_id, document_id, direction, original_amount, balance) \
             VALUES ($1, $2, $3, $4, $4)",
        )
        .bind(document.company_id)
        .bind(document.id)
        .bind(direction)
        .bind(total)
        .execute(&mut **transaction)
        .await
        .map_err(database_error)?;
    }
    Ok(())
}

fn prepare_journal_lines(
    document: &DocumentRow,
    kind: DocumentKind,
    source_lines: &[PostingLine],
) -> Result<Vec<JournalEntryLineResponse>, ApiError> {
    let mut accounts = BTreeMap::<Uuid, (Decimal, Decimal, String)>::new();
    let reverse = kind.is_credit_note();
    let exchange_rate = parse_decimal(&document.exchange_rate)?;
    for line in source_lines {
        let mut add_amount = |account_id: Uuid, debit: bool, amount: Decimal, label: &str| {
            if amount.is_zero() {
                return;
            }
            let side_debit = debit ^ reverse;
            let entry = accounts.entry(account_id).or_insert((
                Decimal::ZERO,
                Decimal::ZERO,
                label.to_owned(),
            ));
            if side_debit {
                entry.0 += amount;
            } else {
                entry.1 += amount;
            }
        };
        let purchase = kind.operation() == "purchase";
        let net_amount = convert_to_functional_currency(line.net_amount, exchange_rate)?;
        add_amount(line.account_id, purchase, net_amount, &line.description);
        if line.tax_amount > Decimal::ZERO {
            let account_id = if purchase {
                line.recoverable_account_id
            } else {
                line.liability_account_id
            }
            .ok_or(ApiError::Validation(
                "An approved tax rule has no posting account.",
            ))?;
            add_amount(
                account_id,
                purchase,
                convert_to_functional_currency(line.tax_amount, exchange_rate)?,
                "Tax",
            );
        }
        if line.withholding_amount > Decimal::ZERO {
            let account_id = if purchase {
                line.liability_account_id
            } else {
                line.recoverable_account_id
            }
            .ok_or(ApiError::Validation(
                "An approved retention rule has no posting account.",
            ))?;
            add_amount(
                account_id,
                !purchase,
                convert_to_functional_currency(line.withholding_amount, exchange_rate)?,
                "Withholding",
            );
        }
        if line
            .tax_rule_type
            .as_ref()
            .is_some_and(|kind| !matches!(kind.as_str(), "tax" | "retention"))
        {
            return Err(ApiError::Internal);
        }
    }
    let purchase = kind.operation() == "purchase";
    add_to_accounts(
        &mut accounts,
        document.control_account_id,
        !purchase,
        convert_to_functional_currency(parse_decimal(&document.total)?, exchange_rate)?,
        "Accounts control",
        reverse,
    );
    let mut lines = accounts
        .into_iter()
        .filter_map(|(account_id, (debit, credit, description))| {
            if debit.is_zero() && credit.is_zero() {
                None
            } else if debit > credit {
                Some(JournalEntryLineResponse {
                    account_id,
                    description,
                    debit: debit - credit,
                    credit: Decimal::ZERO,
                })
            } else if credit > debit {
                Some(JournalEntryLineResponse {
                    account_id,
                    description,
                    debit: Decimal::ZERO,
                    credit: credit - debit,
                })
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let debit_total = lines
        .iter()
        .try_fold(Decimal::ZERO, |total, line| total.checked_add(line.debit));
    let credit_total = lines
        .iter()
        .try_fold(Decimal::ZERO, |total, line| total.checked_add(line.credit));
    if debit_total.is_none() || credit_total.is_none() || debit_total != credit_total {
        return Err(ApiError::Validation(
            "Commercial document entries do not balance.",
        ));
    }
    if lines.len() < 2 || lines.len() > 200 {
        return Err(ApiError::Validation(
            "Commercial document has invalid posting lines.",
        ));
    }
    lines.shrink_to_fit();
    Ok(lines)
}

#[derive(Debug)]
struct JournalEntryLineResponse {
    account_id: Uuid,
    description: String,
    debit: Decimal,
    credit: Decimal,
}

fn add_to_accounts(
    accounts: &mut BTreeMap<Uuid, (Decimal, Decimal, String)>,
    account_id: Uuid,
    debit: bool,
    amount: Decimal,
    description: &str,
    reverse: bool,
) {
    if amount.is_zero() {
        return;
    }
    let entry = accounts.entry(account_id).or_insert((
        Decimal::ZERO,
        Decimal::ZERO,
        description.to_owned(),
    ));
    if debit ^ reverse {
        entry.0 += amount;
    } else {
        entry.1 += amount;
    }
}

async fn purchase_book(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Query(filters): Query<BookFilters>,
) -> Result<Json<Vec<BookRow>>, ApiError> {
    book(state, principal, company_id, filters, "purchase").await
}

async fn sales_book(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Query(filters): Query<BookFilters>,
) -> Result<Json<Vec<BookRow>>, ApiError> {
    book(state, principal, company_id, filters, "sale").await
}

async fn book(
    state: ApiState,
    principal: AuthPrincipal,
    company_id: Uuid,
    filters: BookFilters,
    operation: &str,
) -> Result<Json<Vec<BookRow>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.commercial_documents.view",
    )
    .await?;
    if filters.from > filters.to {
        return Err(ApiError::Validation("Book date range is invalid."));
    }
    let document_types: &[&str] = if operation == "purchase" {
        &[
            "purchase_invoice",
            "purchase_credit_note",
            "purchase_debit_note",
        ]
    } else {
        &["sales_invoice", "sales_credit_note", "sales_debit_note"]
    };
    let rows = sqlx::query_as::<_, BookRow>(
        "SELECT id AS document_id, sequence_number, document_number, document_type, third_party_id, \
                issued_on, accounting_date, currency_code::text AS currency_code, \
                (CASE WHEN document_type IN ('purchase_credit_note', 'sales_credit_note') THEN -subtotal ELSE subtotal END)::text AS subtotal, \
                (CASE WHEN document_type IN ('purchase_credit_note', 'sales_credit_note') THEN -tax_total ELSE tax_total END)::text AS tax_total, \
                (CASE WHEN document_type IN ('purchase_credit_note', 'sales_credit_note') THEN -withholding_total ELSE withholding_total END)::text AS withholding_total, \
                (CASE WHEN document_type IN ('purchase_credit_note', 'sales_credit_note') THEN -total ELSE total END)::text AS total, \
                tax_details, journal_entry_id \
         FROM commercial_documents WHERE company_id = $1 AND document_type = ANY($2) \
           AND status = 'posted' AND accounting_date BETWEEN $3 AND $4 \
         ORDER BY accounting_date, sequence_number",
    )
    .bind(company_id)
    .bind(document_types)
    .bind(filters.from)
    .bind(filters.to)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows))
}

async fn fetch_document(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    document_id: Uuid,
) -> Result<Option<CommercialDocumentResponse>, ApiError> {
    sqlx::query_as::<_, CommercialDocumentResponse>(
        "SELECT id, document_type, sequence_number, document_number, third_party_id, control_account_id, \
                related_document_id, accounting_period_id AS period_id, issued_on, received_on, due_on, accounting_date, \
                currency_code::text AS currency_code, exchange_rate::text AS exchange_rate, description, \
                subtotal::text AS subtotal, tax_total::text AS tax_total, withholding_total::text AS withholding_total, \
                total::text AS total, tax_details, status, journal_entry_id, created_at \
         FROM commercial_documents WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(document_id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)
}

async fn find_idempotent_document(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    idempotency_key: &str,
    payload_hash: &[u8],
) -> Result<Option<CommercialDocumentResponse>, ApiError> {
    let existing = sqlx::query_as::<_, (Uuid, Vec<u8>)>(
        "SELECT id, payload_hash FROM commercial_documents WHERE company_id = $1 AND idempotency_key = $2",
    )
    .bind(company_id)
    .bind(idempotency_key)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)?;
    let Some((id, existing_hash)) = existing else {
        return Ok(None);
    };
    if existing_hash != payload_hash {
        return Err(ApiError::Conflict);
    }
    fetch_document(transaction, company_id, id).await
}

async fn ensure_company_account(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    account_id: Uuid,
) -> Result<(), ApiError> {
    let exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM chart_accounts WHERE company_id = $1 AND id = $2 AND status = 'active' AND allows_posting)",
    )
    .bind(company_id)
    .bind(account_id)
    .fetch_one(pool)
    .await
    .map_err(database_error)?;
    if !exists {
        return Err(ApiError::Validation("Account is invalid for this company."));
    }
    Ok(())
}

async fn ensure_third_party_role(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    third_party_id: Uuid,
    operation: &str,
) -> Result<(), ApiError> {
    let role = if operation == "purchase" {
        "supplier"
    } else {
        "customer"
    };
    let exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM third_party_roles r JOIN third_parties p \
         ON p.company_id = r.company_id AND p.id = r.third_party_id \
         WHERE r.company_id = $1 AND r.third_party_id = $2 AND r.role = $3 AND p.status = 'active')",
    )
    .bind(company_id)
    .bind(third_party_id)
    .bind(role)
    .fetch_one(&mut **transaction)
    .await
    .map_err(database_error)?;
    if !exists {
        return Err(ApiError::Validation(
            "Third party is not active in the required role.",
        ));
    }
    Ok(())
}

async fn ensure_control_account(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    account_id: Uuid,
    operation: &str,
) -> Result<(), ApiError> {
    let row = sqlx::query_as::<_, (String, String, String, bool)>(
        "SELECT account_class, normal_balance, status, allows_posting FROM chart_accounts WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(account_id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::Validation("Control account is invalid for this company."))?;
    let expected = if operation == "purchase" {
        ("liability", "credit")
    } else {
        ("asset", "debit")
    };
    if row.0 != expected.0 || row.1 != expected.1 || row.2 != "active" || !row.3 {
        return Err(ApiError::Validation(
            "Control account has an incompatible classification.",
        ));
    }
    Ok(())
}

async fn ensure_related_document(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    related_id: Option<Uuid>,
    third_party_id: Uuid,
    control_account_id: Uuid,
    kind: DocumentKind,
) -> Result<(), ApiError> {
    let requires_related = kind.is_credit_note() || kind.is_debit_note();
    let Some(related_id) = related_id else {
        return if requires_related {
            Err(ApiError::Validation(
                "Credit and debit notes must reference an original document.",
            ))
        } else {
            Ok(())
        };
    };
    if !requires_related {
        return Err(ApiError::Validation(
            "Invoices cannot reference another document.",
        ));
    }
    let related = sqlx::query_as::<_, (String, Uuid, Uuid, String)>(
        "SELECT document_type, third_party_id, control_account_id, status FROM commercial_documents \
         WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(related_id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::Validation("Related document is invalid for this company."))?;
    if related.0 != kind.original_type()
        || related.1 != third_party_id
        || related.2 != control_account_id
        || !matches!(related.3.as_str(), "approved" | "posted")
    {
        return Err(ApiError::Validation(
            "Related document does not match the note.",
        ));
    }
    Ok(())
}

async fn ensure_open_period(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    period_id: Uuid,
    date: NaiveDate,
) -> Result<(), ApiError> {
    let is_open = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM accounting_periods p JOIN fiscal_years y \
         ON y.company_id = p.company_id AND y.id = p.fiscal_year_id \
         WHERE p.company_id = $1 AND p.id = $2 AND p.status = 'open' AND y.status = 'open' \
           AND p.start_date <= $3 AND p.end_date >= $3 AND y.start_date <= $3 AND y.end_date >= $3)",
    )
    .bind(company_id)
    .bind(period_id)
    .bind(date)
    .fetch_one(&mut **transaction)
    .await
    .map_err(database_error)?;
    if !is_open {
        return Err(ApiError::Validation(
            "Accounting date is outside an open company period.",
        ));
    }
    Ok(())
}

async fn prepare_line(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    operation: &str,
    accounting_date: NaiveDate,
    request: CreateCommercialDocumentLineRequest,
) -> Result<PreparedLine, ApiError> {
    let description = validate_text(&request.description, 500)?;
    let quantity = parse_decimal(&request.quantity)?;
    let unit_price = parse_decimal(&request.unit_price)?;
    let discount = parse_decimal(&request.discount)?;
    if quantity <= Decimal::ZERO || unit_price < Decimal::ZERO || discount < Decimal::ZERO {
        return Err(ApiError::Validation(
            "Commercial document line values are invalid.",
        ));
    }
    ensure_company_account_in_transaction(transaction, company_id, request.account_id).await?;
    let gross = quantity
        .checked_mul(unit_price)
        .ok_or(ApiError::Validation(
            "Commercial document line amount is invalid.",
        ))?;
    if discount > gross {
        return Err(ApiError::Validation(
            "Commercial document discount exceeds its line amount.",
        ));
    }
    let net_amount = gross.checked_sub(discount).ok_or(ApiError::Validation(
        "Commercial document line amount is invalid.",
    ))?;
    validate_amount(net_amount)?;
    let mut tax_amount = Decimal::ZERO;
    let mut withholding_amount = Decimal::ZERO;
    let tax_rule = if let Some(rule_id) = request.tax_rule_id {
        let rule = sqlx::query_as::<_, TaxRuleForLine>(
            "SELECT id, code, version, rule_type, operation_type, rate, effective_from, effective_to, \
                    source_reference, source_version, liability_account_id, recoverable_account_id, status \
             FROM tax_rules WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(rule_id)
        .fetch_optional(&mut **transaction)
        .await
        .map_err(database_error)?
        .ok_or(ApiError::Validation("Tax rule is invalid for this company."))?;
        if rule.status != "approved"
            || (rule.operation_type != "both" && rule.operation_type != operation)
            || rule.effective_from > accounting_date
            || rule.effective_to.is_some_and(|end| end < accounting_date)
        {
            return Err(ApiError::Validation(
                "Tax rule is not approved or effective for this document.",
            ));
        }
        let amount = net_amount
            .checked_mul(rule.rate)
            .ok_or(ApiError::Validation("Tax amount is invalid."))?;
        validate_amount(amount)?;
        if rule.rule_type == "tax" {
            tax_amount = amount;
            let account = if operation == "purchase" {
                rule.recoverable_account_id
            } else {
                rule.liability_account_id
            }
            .ok_or(ApiError::Validation(
                "Tax rule is missing a required company account.",
            ))?;
            ensure_company_account_in_transaction(transaction, company_id, account).await?;
        } else {
            withholding_amount = amount;
            let account = if operation == "purchase" {
                rule.liability_account_id
            } else {
                rule.recoverable_account_id
            }
            .ok_or(ApiError::Validation(
                "Retention rule is missing a required company account.",
            ))?;
            ensure_company_account_in_transaction(transaction, company_id, account).await?;
        }
        Some(rule)
    } else {
        None
    };
    Ok(PreparedLine {
        description,
        quantity,
        unit_price,
        discount,
        net_amount,
        tax_amount,
        withholding_amount,
        account_id: request.account_id,
        tax_rule,
    })
}

async fn ensure_company_account_in_transaction(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    account_id: Uuid,
) -> Result<(), ApiError> {
    let exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM chart_accounts WHERE company_id = $1 AND id = $2 AND status = 'active' AND allows_posting)",
    )
    .bind(company_id)
    .bind(account_id)
    .fetch_one(&mut **transaction)
    .await
    .map_err(database_error)?;
    if !exists {
        return Err(ApiError::Validation("Account is invalid for this company."));
    }
    Ok(())
}

async fn ensure_company_currency(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    currency_code: &str,
) -> Result<String, ApiError> {
    let enabled = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM company_currencies WHERE company_id = $1 AND currency_code = $2 AND enabled)",
    )
    .bind(company_id)
    .bind(currency_code)
    .fetch_one(&mut **transaction)
    .await
    .map_err(database_error)?;
    if !enabled {
        return Err(ApiError::Validation(
            "Currency is not enabled for this company.",
        ));
    }
    let functional_currency = sqlx::query_scalar::<_, Option<String>>(
        "SELECT functional_currency_code::text FROM companies WHERE id = $1",
    )
    .bind(company_id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)?
    .flatten()
    .ok_or(ApiError::Validation(
        "A functional currency must be configured before recording documents.",
    ))?;
    Ok(functional_currency)
}

fn convert_to_functional_currency(
    amount: Decimal,
    exchange_rate: Decimal,
) -> Result<Decimal, ApiError> {
    let converted = amount
        .checked_mul(exchange_rate)
        .ok_or(ApiError::Validation(
            "Converted amount exceeds supported precision.",
        ))?;
    validate_amount(converted)?;
    Ok(converted)
}

fn validate_text(value: &str, max_length: usize) -> Result<String, ApiError> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max_length {
        return Err(ApiError::Validation("Text field is invalid."));
    }
    Ok(value.to_owned())
}

fn validate_code(value: &str) -> Result<String, ApiError> {
    let value = validate_text(value, 50)?;
    if !value
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.'))
    {
        return Err(ApiError::Validation("Tax rule code is invalid."));
    }
    Ok(value.to_ascii_uppercase())
}

fn validate_currency_code(value: &str) -> Result<String, ApiError> {
    let value = value.trim().to_ascii_uppercase();
    if value.len() != 3
        || !value
            .chars()
            .all(|character| character.is_ascii_alphabetic())
    {
        return Err(ApiError::Validation("Currency code is invalid."));
    }
    Ok(value)
}

fn validate_idempotency_key(value: &str) -> Result<String, ApiError> {
    let value = value.trim();
    if value.is_empty() || value.len() > 100 {
        return Err(ApiError::Validation("Idempotency key is invalid."));
    }
    Ok(value.to_owned())
}

fn parse_decimal(value: &str) -> Result<Decimal, ApiError> {
    if value.is_empty()
        || value.len() > 40
        || value.trim() != value
        || value.chars().filter(|character| *character == '.').count() > 1
        || !value
            .chars()
            .enumerate()
            .all(|(index, character)| character.is_ascii_digit() || (character == '.' && index > 0))
    {
        return Err(ApiError::Validation(
            "Amounts must be non-negative decimal strings.",
        ));
    }
    let amount =
        Decimal::from_str(value).map_err(|_| ApiError::Validation("Amount is invalid."))?;
    validate_amount(amount)?;
    Ok(amount)
}

fn validate_amount(amount: Decimal) -> Result<(), ApiError> {
    if amount.is_sign_negative()
        || amount.normalize().scale() > MAX_SCALE
        || amount >= Decimal::from_i128_with_scale(100_000_000_000_000_000_000, 0)
    {
        return Err(ApiError::Validation("Amount exceeds supported precision."));
    }
    Ok(())
}

fn checked_sum(left: Decimal, right: Decimal) -> Result<Decimal, ApiError> {
    let value = left.checked_add(right).ok_or(ApiError::Validation(
        "Commercial document total is invalid.",
    ))?;
    validate_amount(value)?;
    Ok(value)
}

fn decimal_string(value: Decimal) -> String {
    value.normalize().to_string()
}

fn hash_json<T: Serialize>(value: &T) -> Result<Vec<u8>, ApiError> {
    let bytes = serde_json::to_vec(value).map_err(|_| ApiError::Internal)?;
    Ok(Sha256::digest(bytes).to_vec())
}

#[derive(Clone, Copy)]
enum DocumentKind {
    PurchaseInvoice,
    SalesInvoice,
    PurchaseCreditNote,
    SalesCreditNote,
    PurchaseDebitNote,
    SalesDebitNote,
}

impl DocumentKind {
    fn parse(value: &str) -> Result<Self, ApiError> {
        match value {
            "purchase_invoice" => Ok(Self::PurchaseInvoice),
            "sales_invoice" => Ok(Self::SalesInvoice),
            "purchase_credit_note" => Ok(Self::PurchaseCreditNote),
            "sales_credit_note" => Ok(Self::SalesCreditNote),
            "purchase_debit_note" => Ok(Self::PurchaseDebitNote),
            "sales_debit_note" => Ok(Self::SalesDebitNote),
            _ => Err(ApiError::Validation("Commercial document type is invalid.")),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::PurchaseInvoice => "purchase_invoice",
            Self::SalesInvoice => "sales_invoice",
            Self::PurchaseCreditNote => "purchase_credit_note",
            Self::SalesCreditNote => "sales_credit_note",
            Self::PurchaseDebitNote => "purchase_debit_note",
            Self::SalesDebitNote => "sales_debit_note",
        }
    }

    fn operation(self) -> &'static str {
        match self {
            Self::PurchaseInvoice | Self::PurchaseCreditNote | Self::PurchaseDebitNote => {
                "purchase"
            }
            Self::SalesInvoice | Self::SalesCreditNote | Self::SalesDebitNote => "sale",
        }
    }

    fn is_credit_note(self) -> bool {
        matches!(self, Self::PurchaseCreditNote | Self::SalesCreditNote)
    }

    fn is_debit_note(self) -> bool {
        matches!(self, Self::PurchaseDebitNote | Self::SalesDebitNote)
    }

    fn original_type(self) -> &'static str {
        match self.operation() {
            "purchase" => "purchase_invoice",
            _ => "sales_invoice",
        }
    }

    fn label(self) -> &'static str {
        match self.operation() {
            "purchase" => "Purchase document",
            _ => "Sales document",
        }
    }
}
