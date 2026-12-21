use std::{collections::HashMap, str::FromStr};

use accounting_domain::{DateRange, DomainError, JournalEntryDraft, JournalEntryLine};
use axum::{
    Json, Router,
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{Executor, FromRow, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    ApiState,
    auth::AuthPrincipal,
    error::ApiError,
    platform::{
        database_error, require_company_permission, write_audit_event,
        write_audit_event_with_reason,
    },
};

#[derive(Debug, Deserialize)]
pub struct CreateJournalEntryRequest {
    pub idempotency_key: String,
    pub period_id: Uuid,
    pub entry_date: NaiveDate,
    pub reference: Option<String>,
    pub description: String,
    pub lines: Vec<CreateJournalEntryLineRequest>,
}

#[derive(Debug, Deserialize)]
pub struct CreateJournalEntryLineRequest {
    pub account_id: Uuid,
    pub description: Option<String>,
    pub debit: String,
    pub credit: String,
}

#[derive(Debug, Deserialize)]
pub struct ReverseJournalEntryRequest {
    pub idempotency_key: String,
    pub reversal_date: NaiveDate,
    pub reason: String,
}

#[derive(Debug, Deserialize)]
pub struct ReportDateFilter {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

#[derive(Debug, Serialize)]
pub struct JournalEntryResponse {
    pub id: Uuid,
    pub period_id: Uuid,
    pub entry_date: NaiveDate,
    pub reference: Option<String>,
    pub description: String,
    pub status: String,
    pub reversal_of: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub posted_at: Option<DateTime<Utc>>,
    pub total_debit: String,
    pub total_credit: String,
    pub lines: Vec<JournalEntryLineResponse>,
}

#[derive(Debug, Serialize)]
struct SourceJournalEntryResponse {
    #[serde(flatten)]
    entry: JournalEntryResponse,
    source_document_id: Option<Uuid>,
    source_treasury_transaction_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct JournalEntryLineResponse {
    pub line_number: i32,
    pub account_id: Uuid,
    pub account_code: String,
    pub account_name: String,
    pub description: Option<String>,
    pub debit: String,
    pub credit: String,
}

#[derive(Debug, FromRow)]
struct JournalEntryRow {
    id: Uuid,
    period_id: Uuid,
    entry_date: NaiveDate,
    reference: Option<String>,
    description: String,
    status: String,
    reversal_of: Option<Uuid>,
    created_at: DateTime<Utc>,
    posted_at: Option<DateTime<Utc>>,
    total_debit: Decimal,
    total_credit: Decimal,
}

#[derive(Debug, FromRow)]
struct JournalEntryLineRow {
    journal_entry_id: Uuid,
    line_number: i32,
    account_id: Uuid,
    account_code: String,
    account_name: String,
    description: Option<String>,
    debit: Decimal,
    credit: Decimal,
}

impl From<JournalEntryLineRow> for JournalEntryLineResponse {
    fn from(row: JournalEntryLineRow) -> Self {
        Self {
            line_number: row.line_number,
            account_id: row.account_id,
            account_code: row.account_code,
            account_name: row.account_name,
            description: row.description,
            debit: decimal_string(row.debit),
            credit: decimal_string(row.credit),
        }
    }
}

impl From<JournalEntryRow> for JournalEntryResponse {
    fn from(row: JournalEntryRow) -> Self {
        Self {
            id: row.id,
            period_id: row.period_id,
            entry_date: row.entry_date,
            reference: row.reference,
            description: row.description,
            status: row.status,
            reversal_of: row.reversal_of,
            created_at: row.created_at,
            posted_at: row.posted_at,
            total_debit: decimal_string(row.total_debit),
            total_credit: decimal_string(row.total_credit),
            lines: Vec::new(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct LedgerLineResponse {
    pub journal_entry_id: Uuid,
    pub entry_date: NaiveDate,
    pub reference: Option<String>,
    pub description: String,
    pub line_description: Option<String>,
    pub debit: String,
    pub credit: String,
    pub running_balance: String,
}

#[derive(Debug, FromRow)]
struct LedgerLineRow {
    journal_entry_id: Uuid,
    entry_date: NaiveDate,
    reference: Option<String>,
    description: String,
    line_description: Option<String>,
    debit: Decimal,
    credit: Decimal,
    running_balance: Decimal,
}

impl From<LedgerLineRow> for LedgerLineResponse {
    fn from(row: LedgerLineRow) -> Self {
        Self {
            journal_entry_id: row.journal_entry_id,
            entry_date: row.entry_date,
            reference: row.reference,
            description: row.description,
            line_description: row.line_description,
            debit: decimal_string(row.debit),
            credit: decimal_string(row.credit),
            running_balance: decimal_string(row.running_balance),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TrialBalanceRowResponse {
    pub account_id: Uuid,
    pub code: String,
    pub name: String,
    pub debit_total: String,
    pub credit_total: String,
    pub balance_debit: String,
    pub balance_credit: String,
}

#[derive(Debug, FromRow)]
struct TrialBalanceRow {
    account_id: Uuid,
    code: String,
    name: String,
    debit_total: Decimal,
    credit_total: Decimal,
    balance_debit: Decimal,
    balance_credit: Decimal,
}

impl From<TrialBalanceRow> for TrialBalanceRowResponse {
    fn from(row: TrialBalanceRow) -> Self {
        Self {
            account_id: row.account_id,
            code: row.code,
            name: row.name,
            debit_total: decimal_string(row.debit_total),
            credit_total: decimal_string(row.credit_total),
            balance_debit: decimal_string(row.balance_debit),
            balance_credit: decimal_string(row.balance_credit),
        }
    }
}

struct PreparedLine {
    account_id: Uuid,
    description: Option<String>,
    debit: Decimal,
    credit: Decimal,
}

struct PreparedEntry {
    idempotency_key: String,
    period_id: Uuid,
    entry_date: NaiveDate,
    reference: Option<String>,
    description: String,
    lines: Vec<PreparedLine>,
    draft: JournalEntryDraft,
    payload_hash: Vec<u8>,
}

#[derive(FromRow)]
struct OriginalEntry {
    organization_id: Uuid,
    reference: Option<String>,
    description: String,
    status: String,
}

#[derive(FromRow)]
struct PostingPeriod {
    id: Uuid,
    period_status: String,
    fiscal_year_status: String,
    period_start: NaiveDate,
    period_end: NaiveDate,
    fiscal_year_start: NaiveDate,
    fiscal_year_end: NaiveDate,
}

#[derive(Serialize)]
struct HashableLine {
    account_id: Uuid,
    description: Option<String>,
    debit: String,
    credit: String,
}

#[derive(Serialize)]
struct HashableEntry<'a> {
    period_id: Uuid,
    entry_date: NaiveDate,
    reference: &'a Option<String>,
    description: &'a str,
    lines: Vec<HashableLine>,
}

pub fn routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/api/v1/companies/{company_id}/journal-entries",
            get(list_journal_entries).post(create_journal_entry),
        )
        .route(
            "/api/v1/companies/{company_id}/journal-entries/{entry_id}",
            get(get_journal_entry),
        )
        .route(
            "/api/v1/companies/{company_id}/journal-entries/{entry_id}/post",
            post(post_journal_entry),
        )
        .route(
            "/api/v1/companies/{company_id}/journal-entries/{entry_id}/reverse",
            post(reverse_journal_entry),
        )
        .route(
            "/api/v1/companies/{company_id}/accounts/{account_id}/ledger",
            get(account_ledger),
        )
        .route(
            "/api/v1/companies/{company_id}/trial-balance",
            get(trial_balance),
        )
}

async fn get_journal_entry(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, entry_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<SourceJournalEntryResponse>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.journal_entries.view",
    )
    .await?;
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let (source_document_id, source_treasury_transaction_id) = sqlx::query_as::<
        _,
        (Option<Uuid>, Option<Uuid>),
    >(
        "SELECT source_document_id, source_treasury_transaction_id FROM journal_entries WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(entry_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    let entry = fetch_entry(&mut transaction, company_id, entry_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    transaction.commit().await.map_err(database_error)?;
    Ok(Json(SourceJournalEntryResponse {
        entry,
        source_document_id,
        source_treasury_transaction_id,
    }))
}

pub async fn create_journal_entry(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(request): Json<CreateJournalEntryRequest>,
) -> Result<(StatusCode, Json<JournalEntryResponse>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.journal_entries.manage",
    )
    .await?;

    let prepared = prepare_entry(&principal, company_id, request)?;
    let mut transaction = state.pool().begin().await.map_err(database_error)?;

    if let Some(response) = find_idempotent_entry(
        &mut transaction,
        company_id,
        &prepared.idempotency_key,
        &prepared.payload_hash,
    )
    .await?
    {
        transaction.commit().await.map_err(database_error)?;
        return Ok((StatusCode::OK, Json(response)));
    }

    validate_period(
        &mut transaction,
        company_id,
        prepared.period_id,
        prepared.entry_date,
    )
    .await?;
    validate_account_ids(
        &mut transaction,
        company_id,
        prepared.lines.iter().map(|line| line.account_id),
    )
    .await?;

    let entry_id = Uuid::new_v4();
    let inserted_id = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO journal_entries \
         (id, organization_id, company_id, accounting_period_id, entry_date, reference, description, idempotency_key, payload_hash, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
         ON CONFLICT (company_id, idempotency_key) DO NOTHING RETURNING id",
    )
    .bind(entry_id)
    .bind(principal.organization_id)
    .bind(company_id)
    .bind(prepared.period_id)
    .bind(prepared.entry_date)
    .bind(&prepared.reference)
    .bind(&prepared.description)
    .bind(&prepared.idempotency_key)
    .bind(&prepared.payload_hash)
    .bind(principal.user_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?;

    let Some(entry_id) = inserted_id else {
        if let Some(response) = find_idempotent_entry(
            &mut transaction,
            company_id,
            &prepared.idempotency_key,
            &prepared.payload_hash,
        )
        .await?
        {
            transaction.commit().await.map_err(database_error)?;
            return Ok((StatusCode::OK, Json(response)));
        }
        return Err(ApiError::Conflict);
    };

    for (index, line) in prepared.lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO journal_entry_lines \
             (id, company_id, journal_entry_id, account_id, line_number, description, debit, credit) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(company_id)
        .bind(entry_id)
        .bind(line.account_id)
        .bind(index as i32 + 1)
        .bind(&line.description)
        .bind(line.debit)
        .bind(line.credit)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    }

    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "journal_entry.created",
        "journal_entry",
        Some(entry_id.to_string()),
        json!({
            "period_id": prepared.period_id,
            "entry_date": prepared.entry_date,
            "line_count": prepared.lines.len(),
            "debit_total": decimal_string(prepared.draft.debit_total()),
            "credit_total": decimal_string(prepared.draft.credit_total())
        }),
    )
    .await
    .map_err(database_error)?;

    let response = fetch_entry(&mut transaction, company_id, entry_id)
        .await?
        .ok_or(ApiError::Internal)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(response)))
}

pub async fn post_journal_entry(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, entry_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<JournalEntryResponse>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.journal_entries.manage",
    )
    .await?;

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let status = sqlx::query_scalar::<_, String>(
        "SELECT status FROM journal_entries WHERE company_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(company_id)
    .bind(entry_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;

    if status != "draft" {
        let response = fetch_entry(&mut transaction, company_id, entry_id)
            .await?
            .ok_or(ApiError::NotFound)?;
        transaction.commit().await.map_err(database_error)?;
        return Ok(Json(response));
    }

    let entry = sqlx::query_as::<_, (Uuid, NaiveDate)>(
        "SELECT accounting_period_id, entry_date FROM journal_entries WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(entry_id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    validate_period(&mut transaction, company_id, entry.0, entry.1).await?;
    validate_entry_lines(&mut transaction, company_id, entry_id).await?;

    sqlx::query(
        "UPDATE journal_entries SET status = 'posted', posted_by = $3, posted_at = now() \
         WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(entry_id)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "journal_entry.posted",
        "journal_entry",
        Some(entry_id.to_string()),
        json!({"period_id": entry.0}),
    )
    .await
    .map_err(database_error)?;

    let response = fetch_entry(&mut transaction, company_id, entry_id)
        .await?
        .ok_or(ApiError::Internal)?;
    transaction.commit().await.map_err(database_error)?;
    Ok(Json(response))
}

pub async fn reverse_journal_entry(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, entry_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<ReverseJournalEntryRequest>,
) -> Result<(StatusCode, Json<JournalEntryResponse>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.journal_entries.manage",
    )
    .await?;
    let idempotency_key = validate_idempotency_key(&request.idempotency_key)?;
    let reason = validate_text(&request.reason, 500, "Reversal reason is invalid.")?;
    if reason.chars().count() < 3 {
        return Err(ApiError::Validation("Reversal reason is invalid."));
    }
    let payload_hash = hash_json(&json!({
        "reversal_of": entry_id,
        "reversal_date": request.reversal_date,
        "reason": reason
    }))?;

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    if let Some(response) = find_idempotent_entry(
        &mut transaction,
        company_id,
        &idempotency_key,
        &payload_hash,
    )
    .await?
    {
        transaction.commit().await.map_err(database_error)?;
        return Ok((StatusCode::OK, Json(response)));
    }

    let original = sqlx::query_as::<_, OriginalEntry>(
        "SELECT organization_id, reference, description, status \
         FROM journal_entries WHERE company_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(company_id)
    .bind(entry_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    if let Some(response) = find_idempotent_entry(
        &mut transaction,
        company_id,
        &idempotency_key,
        &payload_hash,
    )
    .await?
    {
        transaction.commit().await.map_err(database_error)?;
        return Ok((StatusCode::OK, Json(response)));
    }
    if original.status != "posted" {
        return Err(ApiError::Conflict);
    }

    let period_id =
        find_open_period_for_date(&mut transaction, company_id, request.reversal_date).await?;
    let original_lines = sqlx::query_as::<_, (Uuid, Option<String>, Decimal, Decimal)>(
        "SELECT account_id, description, debit, credit FROM journal_entry_lines \
         WHERE company_id = $1 AND journal_entry_id = $2 ORDER BY line_number",
    )
    .bind(company_id)
    .bind(entry_id)
    .fetch_all(&mut *transaction)
    .await
    .map_err(database_error)?;
    let reverse_lines = original_lines
        .iter()
        .map(|(account_id, _, debit, credit)| {
            JournalEntryLine::new(*account_id, *credit, *debit).map_err(map_domain_validation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let reversal_draft = JournalEntryDraft::new(
        original.organization_id,
        company_id,
        period_id,
        request.reversal_date,
        reverse_lines,
    )
    .map_err(map_domain_validation)?;
    validate_account_ids(
        &mut transaction,
        company_id,
        original_lines
            .iter()
            .map(|(account_id, _, _, _)| *account_id),
    )
    .await?;

    let reversal_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO journal_entries \
         (id, organization_id, company_id, accounting_period_id, entry_date, reference, description, idempotency_key, payload_hash, reversal_of, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(reversal_id)
    .bind(principal.organization_id)
    .bind(company_id)
    .bind(period_id)
    .bind(request.reversal_date)
    .bind(format_reversal_reference(original.reference.as_deref(), entry_id))
    .bind(
        format!("Reversal: {}", original.description)
            .chars()
            .take(500)
            .collect::<String>(),
    )
    .bind(&idempotency_key)
    .bind(&payload_hash)
    .bind(entry_id)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;

    for (index, (account_id, description, _, _)) in original_lines.iter().enumerate() {
        let reversal_line = reversal_draft.lines.get(index).ok_or(ApiError::Internal)?;
        sqlx::query(
            "INSERT INTO journal_entry_lines \
             (id, company_id, journal_entry_id, account_id, line_number, description, debit, credit) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(company_id)
        .bind(reversal_id)
        .bind(account_id)
        .bind(index as i32 + 1)
        .bind(description)
        .bind(reversal_line.debit)
        .bind(reversal_line.credit)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    }

    validate_entry_lines(&mut transaction, company_id, reversal_id).await?;
    sqlx::query(
        "UPDATE journal_entries SET status = 'posted', posted_by = $3, posted_at = now() \
         WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(reversal_id)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    sqlx::query(
        "UPDATE journal_entries SET status = 'reversed', reversed_by = $3, reversed_at = now() \
         WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(entry_id)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;

    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "journal_entry.created",
        "journal_entry",
        Some(reversal_id.to_string()),
        json!({
            "reversal_of": entry_id,
            "period_id": period_id,
            "debit_total": decimal_string(reversal_draft.debit_total()),
            "credit_total": decimal_string(reversal_draft.credit_total())
        }),
    )
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "journal_entry.posted",
        "journal_entry",
        Some(reversal_id.to_string()),
        json!({"reversal_of": entry_id, "period_id": period_id}),
    )
    .await
    .map_err(database_error)?;
    write_audit_event_with_reason(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "journal_entry.reversed",
        "journal_entry",
        Some(entry_id.to_string()),
        Some(&reason),
        json!({"reversal_entry_id": reversal_id}),
    )
    .await
    .map_err(database_error)?;

    let response = fetch_entry(&mut transaction, company_id, reversal_id)
        .await?
        .ok_or(ApiError::Internal)?;
    transaction.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(response)))
}

pub async fn list_journal_entries(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Query(filters): Query<ReportDateFilter>,
) -> Result<Json<Vec<JournalEntryResponse>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.journal_entries.view",
    )
    .await?;
    validate_date_range(filters.from, filters.to)?;
    let rows = sqlx::query_as::<_, JournalEntryRow>(
        "SELECT e.id, e.accounting_period_id AS period_id, e.entry_date, e.reference, e.description, \
                e.status, e.reversal_of, e.created_at, e.posted_at, \
                COALESCE(SUM(l.debit), 0) AS total_debit, COALESCE(SUM(l.credit), 0) AS total_credit \
         FROM journal_entries e LEFT JOIN journal_entry_lines l \
           ON l.company_id = e.company_id AND l.journal_entry_id = e.id \
         WHERE e.company_id = $1 AND e.status IN ('posted', 'reversed') \
           AND e.entry_date BETWEEN $2 AND $3 \
         GROUP BY e.id ORDER BY e.entry_date, e.created_at, e.id",
    )
    .bind(company_id)
    .bind(filters.from)
    .bind(filters.to)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    let mut entries = rows
        .into_iter()
        .map(JournalEntryResponse::from)
        .collect::<Vec<_>>();
    let entry_ids = entries.iter().map(|entry| entry.id).collect::<Vec<_>>();
    let lines = load_entry_lines(state.pool(), company_id, &entry_ids).await?;
    attach_entry_lines(&mut entries, lines);
    Ok(Json(entries))
}

pub async fn account_ledger(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, account_id)): Path<(Uuid, Uuid)>,
    Query(filters): Query<ReportDateFilter>,
) -> Result<Json<Vec<LedgerLineResponse>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.journal_entries.view",
    )
    .await?;
    validate_date_range(filters.from, filters.to)?;
    let account_exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM chart_accounts WHERE company_id = $1 AND id = $2)",
    )
    .bind(company_id)
    .bind(account_id)
    .fetch_one(state.pool())
    .await
    .map_err(database_error)?;
    if !account_exists {
        return Err(ApiError::NotFound);
    }

    let lines = sqlx::query_as::<_, LedgerLineRow>(
        "WITH account_lines AS ( \
            SELECT e.id AS journal_entry_id, e.entry_date, e.reference, e.description, \
                   l.description AS line_description, l.line_number, l.debit, l.credit, \
                   SUM(CASE WHEN a.normal_balance = 'debit' THEN l.debit - l.credit ELSE l.credit - l.debit END) \
                       OVER (ORDER BY e.entry_date, e.posted_at, e.id, l.line_number \
                       ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW) AS running_balance \
            FROM journal_entries e JOIN journal_entry_lines l \
              ON l.company_id = e.company_id AND l.journal_entry_id = e.id \
            JOIN chart_accounts a ON a.company_id = l.company_id AND a.id = l.account_id \
            WHERE e.company_id = $1 AND l.account_id = $2 \
              AND e.status IN ('posted', 'reversed') AND e.entry_date <= $4 \
         ) \
         SELECT journal_entry_id, entry_date, reference, description, line_description, debit, credit, running_balance \
         FROM account_lines WHERE entry_date >= $3 \
         ORDER BY entry_date, journal_entry_id, line_number",
    )
    .bind(company_id)
    .bind(account_id)
    .bind(filters.from)
    .bind(filters.to)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;

    Ok(Json(lines.into_iter().map(Into::into).collect()))
}

pub async fn trial_balance(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Query(filters): Query<ReportDateFilter>,
) -> Result<Json<Vec<TrialBalanceRowResponse>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.journal_entries.view",
    )
    .await?;
    validate_date_range(filters.from, filters.to)?;
    let rows = sqlx::query_as::<_, TrialBalanceRow>(
        "SELECT a.id AS account_id, a.code, a.name, SUM(l.debit) AS debit_total, SUM(l.credit) AS credit_total, \
                GREATEST(SUM(l.debit) - SUM(l.credit), 0) AS balance_debit, \
                GREATEST(SUM(l.credit) - SUM(l.debit), 0) AS balance_credit \
         FROM chart_accounts a \
         JOIN journal_entry_lines l ON l.company_id = a.company_id AND l.account_id = a.id \
         JOIN journal_entries e ON e.company_id = l.company_id AND e.id = l.journal_entry_id \
         WHERE a.company_id = $1 AND e.status IN ('posted', 'reversed') \
           AND e.entry_date BETWEEN $2 AND $3 \
         GROUP BY a.id ORDER BY a.code",
    )
    .bind(company_id)
    .bind(filters.from)
    .bind(filters.to)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;

    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

fn prepare_entry(
    principal: &AuthPrincipal,
    company_id: Uuid,
    request: CreateJournalEntryRequest,
) -> Result<PreparedEntry, ApiError> {
    let idempotency_key = validate_idempotency_key(&request.idempotency_key)?;
    let description = validate_text(&request.description, 500, "Journal description is invalid.")?;
    let reference = request
        .reference
        .map(|value| validate_text(&value, 100, "Journal reference is invalid."))
        .transpose()?;
    if request.lines.len() < 2 || request.lines.len() > 200 {
        return Err(ApiError::Validation(
            "Journal entries require 2 to 200 lines.",
        ));
    }

    let mut lines = Vec::with_capacity(request.lines.len());
    let mut domain_lines = Vec::with_capacity(request.lines.len());
    for line in request.lines {
        let debit = parse_amount(&line.debit)?;
        let credit = parse_amount(&line.credit)?;
        let description = line
            .description
            .map(|value| validate_text(&value, 500, "Journal line description is invalid."))
            .transpose()?;
        let domain_line =
            JournalEntryLine::new(line.account_id, debit, credit).map_err(map_domain_validation)?;
        domain_lines.push(domain_line);
        lines.push(PreparedLine {
            account_id: line.account_id,
            description,
            debit,
            credit,
        });
    }
    let draft = JournalEntryDraft::new(
        principal.organization_id,
        company_id,
        request.period_id,
        request.entry_date,
        domain_lines,
    )
    .map_err(map_domain_validation)?;
    let hashable = HashableEntry {
        period_id: request.period_id,
        entry_date: request.entry_date,
        reference: &reference,
        description: &description,
        lines: lines
            .iter()
            .map(|line| HashableLine {
                account_id: line.account_id,
                description: line.description.clone(),
                debit: decimal_string(line.debit),
                credit: decimal_string(line.credit),
            })
            .collect(),
    };
    let payload_hash = hash_serializable(&hashable)?;

    Ok(PreparedEntry {
        idempotency_key,
        period_id: request.period_id,
        entry_date: request.entry_date,
        reference,
        description,
        lines,
        draft,
        payload_hash,
    })
}

fn parse_amount(value: &str) -> Result<Decimal, ApiError> {
    if value.is_empty()
        || value.len() > 32
        || value.trim() != value
        || !value
            .chars()
            .enumerate()
            .all(|(index, character)| character.is_ascii_digit() || (character == '.' && index > 0))
        || value.chars().filter(|character| *character == '.').count() > 1
    {
        return Err(ApiError::Validation(
            "Journal entry amounts must be decimal strings.",
        ));
    }
    Decimal::from_str(value).map_err(|_| ApiError::Validation("Journal entry amount is invalid."))
}

fn validate_idempotency_key(value: &str) -> Result<String, ApiError> {
    let value = value.trim();
    if value.is_empty() || value.len() > 100 || value.chars().any(char::is_whitespace) {
        return Err(ApiError::Validation("Idempotency key is invalid."));
    }
    Ok(value.to_owned())
}

fn validate_text(
    value: &str,
    max_length: usize,
    message: &'static str,
) -> Result<String, ApiError> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max_length {
        return Err(ApiError::Validation(message));
    }
    Ok(value.to_owned())
}

fn validate_date_range(from: NaiveDate, to: NaiveDate) -> Result<(), ApiError> {
    DateRange::new(from, to)
        .map(|_| ())
        .map_err(|_| ApiError::Validation("Report date range is invalid."))
}

fn map_domain_validation(error: DomainError) -> ApiError {
    tracing::debug!(%error, "journal entry domain validation failed");
    ApiError::Validation("Journal entry lines must have positive amounts and balance exactly.")
}

fn decimal_string(value: Decimal) -> String {
    value.normalize().to_string()
}

fn hash_serializable(value: &impl Serialize) -> Result<Vec<u8>, ApiError> {
    let bytes = serde_json::to_vec(value).map_err(|_| ApiError::Internal)?;
    Ok(Sha256::digest(bytes).to_vec())
}

fn hash_json(value: &serde_json::Value) -> Result<Vec<u8>, ApiError> {
    let bytes = serde_json::to_vec(value).map_err(|_| ApiError::Internal)?;
    Ok(Sha256::digest(bytes).to_vec())
}

async fn find_idempotent_entry(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    idempotency_key: &str,
    payload_hash: &[u8],
) -> Result<Option<JournalEntryResponse>, ApiError> {
    let existing = sqlx::query_as::<_, (Uuid, Vec<u8>)>(
        "SELECT id, payload_hash FROM journal_entries WHERE company_id = $1 AND idempotency_key = $2",
    )
    .bind(company_id)
    .bind(idempotency_key)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)?;
    let Some((entry_id, existing_hash)) = existing else {
        return Ok(None);
    };
    if existing_hash != payload_hash {
        return Err(ApiError::Conflict);
    }
    fetch_entry(transaction, company_id, entry_id)
        .await?
        .map(Some)
        .ok_or(ApiError::Internal)
}

async fn fetch_entry(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    entry_id: Uuid,
) -> Result<Option<JournalEntryResponse>, ApiError> {
    const ENTRY_QUERY: &str = "SELECT e.id, e.accounting_period_id AS period_id, e.entry_date, e.reference, e.description, \
                               e.status, e.reversal_of, e.created_at, e.posted_at, \
                               COALESCE(SUM(l.debit), 0) AS total_debit, COALESCE(SUM(l.credit), 0) AS total_credit \
                               FROM journal_entries e LEFT JOIN journal_entry_lines l \
                                 ON l.company_id = e.company_id AND l.journal_entry_id = e.id \
                               WHERE e.company_id = $1 AND e.id = $2 GROUP BY e.id";
    let row = sqlx::query_as::<_, JournalEntryRow>(ENTRY_QUERY)
        .bind(company_id)
        .bind(entry_id)
        .fetch_optional(&mut **transaction)
        .await
        .map_err(database_error)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let mut entry: JournalEntryResponse = row.into();
    let lines = load_entry_lines(&mut **transaction, company_id, &[entry_id]).await?;
    attach_entry_lines(std::slice::from_mut(&mut entry), lines);
    Ok(Some(entry))
}

async fn load_entry_lines<'e, E>(
    executor: E,
    company_id: Uuid,
    entry_ids: &[Uuid],
) -> Result<Vec<JournalEntryLineRow>, ApiError>
where
    E: Executor<'e, Database = Postgres>,
{
    if entry_ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_as::<_, JournalEntryLineRow>(
        "SELECT l.journal_entry_id, l.line_number, l.account_id, a.code AS account_code, \
                a.name AS account_name, l.description, l.debit, l.credit \
         FROM journal_entry_lines l JOIN chart_accounts a \
           ON a.company_id = l.company_id AND a.id = l.account_id \
         WHERE l.company_id = $1 AND l.journal_entry_id = ANY($2) \
         ORDER BY l.journal_entry_id, l.line_number",
    )
    .bind(company_id)
    .bind(entry_ids.to_vec())
    .fetch_all(executor)
    .await
    .map_err(database_error)
}

fn attach_entry_lines(entries: &mut [JournalEntryResponse], rows: Vec<JournalEntryLineRow>) {
    let mut lines_by_entry = HashMap::<Uuid, Vec<JournalEntryLineResponse>>::new();
    for row in rows {
        lines_by_entry
            .entry(row.journal_entry_id)
            .or_default()
            .push(row.into());
    }
    for entry in entries {
        entry.lines = lines_by_entry.remove(&entry.id).unwrap_or_default();
    }
}

async fn validate_period(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    period_id: Uuid,
    entry_date: NaiveDate,
) -> Result<(), ApiError> {
    let period = sqlx::query_as::<_, PostingPeriod>(
        "SELECT p.id, p.status AS period_status, fy.status AS fiscal_year_status, \
                p.start_date AS period_start, p.end_date AS period_end, \
                fy.start_date AS fiscal_year_start, fy.end_date AS fiscal_year_end \
         FROM accounting_periods p JOIN fiscal_years fy \
           ON fy.company_id = p.company_id AND fy.id = p.fiscal_year_id \
         WHERE p.company_id = $1 AND p.id = $2 FOR UPDATE OF p, fy",
    )
    .bind(company_id)
    .bind(period_id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::Validation("Accounting period is invalid."))?;

    if period.period_status != "open" || period.fiscal_year_status != "open" {
        return Err(ApiError::Conflict);
    }
    if entry_date < period.period_start
        || entry_date > period.period_end
        || entry_date < period.fiscal_year_start
        || entry_date > period.fiscal_year_end
    {
        return Err(ApiError::Validation(
            "Journal entry date must be within the selected open period.",
        ));
    }
    Ok(())
}

async fn find_open_period_for_date(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    entry_date: NaiveDate,
) -> Result<Uuid, ApiError> {
    let period = sqlx::query_as::<_, PostingPeriod>(
        "SELECT p.id, p.status AS period_status, fy.status AS fiscal_year_status, \
                p.start_date AS period_start, p.end_date AS period_end, \
                fy.start_date AS fiscal_year_start, fy.end_date AS fiscal_year_end \
         FROM accounting_periods p JOIN fiscal_years fy \
           ON fy.company_id = p.company_id AND fy.id = p.fiscal_year_id \
         WHERE p.company_id = $1 AND p.start_date <= $2 AND p.end_date >= $2 \
         ORDER BY p.start_date LIMIT 1 FOR UPDATE OF p, fy",
    )
    .bind(company_id)
    .bind(entry_date)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::Validation(
        "Reversal date is outside an accounting period.",
    ))?;
    if period.period_status != "open" || period.fiscal_year_status != "open" {
        return Err(ApiError::Conflict);
    }
    if entry_date < period.fiscal_year_start || entry_date > period.fiscal_year_end {
        return Err(ApiError::Validation("Reversal date is invalid."));
    }
    Ok(period.id)
}

async fn validate_account_ids(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    account_ids: impl IntoIterator<Item = Uuid>,
) -> Result<(), ApiError> {
    let mut account_ids = account_ids.into_iter().collect::<Vec<_>>();
    account_ids.sort_unstable();
    account_ids.dedup();
    let active_account_ids = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM chart_accounts WHERE company_id = $1 AND id = ANY($2) \
         AND status = 'active' AND allows_posting = TRUE ORDER BY id FOR SHARE",
    )
    .bind(company_id)
    .bind(&account_ids)
    .fetch_all(&mut **transaction)
    .await
    .map_err(database_error)?;
    if active_account_ids.len() != account_ids.len() {
        return Err(ApiError::Validation(
            "Every journal account must be active, postable, and belong to this company.",
        ));
    }
    Ok(())
}

async fn validate_entry_lines(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    entry_id: Uuid,
) -> Result<(), ApiError> {
    let (line_count, debit_total, credit_total) = sqlx::query_as::<_, (i64, Decimal, Decimal)>(
        "SELECT count(*), COALESCE(sum(debit), 0), COALESCE(sum(credit), 0) \
         FROM journal_entry_lines WHERE company_id = $1 AND journal_entry_id = $2",
    )
    .bind(company_id)
    .bind(entry_id)
    .fetch_one(&mut **transaction)
    .await
    .map_err(database_error)?;
    if line_count < 2 || debit_total == Decimal::ZERO || debit_total != credit_total {
        return Err(ApiError::Validation(
            "Journal entry must contain at least two balanced lines.",
        ));
    }
    let account_ids = sqlx::query_scalar::<_, Uuid>(
        "SELECT account_id FROM journal_entry_lines WHERE company_id = $1 AND journal_entry_id = $2",
    )
    .bind(company_id)
    .bind(entry_id)
    .fetch_all(&mut **transaction)
    .await
    .map_err(database_error)?;
    validate_account_ids(transaction, company_id, account_ids).await
}

fn format_reversal_reference(reference: Option<&str>, original_id: Uuid) -> Option<String> {
    let prefix = format!("REV-{original_id}");
    let value = reference.map_or(prefix.clone(), |reference| format!("{prefix}-{reference}"));
    Some(value.chars().take(100).collect())
}
