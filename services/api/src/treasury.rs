use std::{collections::BTreeMap, str::FromStr};

use axum::{
    Json, Router,
    extract::{Extension, Path, Query, State},
    routing::get,
};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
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
            "/api/v1/companies/{company_id}/treasury-accounts",
            get(list_treasury_accounts).post(create_treasury_account),
        )
        .route(
            "/api/v1/companies/{company_id}/treasury-balances",
            get(list_open_balances),
        )
        .route(
            "/api/v1/companies/{company_id}/treasury-transactions",
            get(list_treasury_transactions).post(create_treasury_transaction),
        )
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateTreasuryAccountRequest {
    name: String,
    account_type: String,
    currency_code: String,
    chart_account_id: Uuid,
    bank_name: Option<String>,
}

#[derive(Debug, Serialize)]
struct TreasuryAccountResponse {
    id: Uuid,
    name: String,
    account_type: String,
    currency_code: String,
    chart_account_id: Uuid,
    bank_name: Option<String>,
    status: String,
    balance: String,
    ledger_balance: String,
}

#[derive(Debug, FromRow)]
struct TreasuryAccountRow {
    id: Uuid,
    name: String,
    account_type: String,
    currency_code: String,
    chart_account_id: Uuid,
    bank_name: Option<String>,
    status: String,
    balance: Decimal,
    ledger_balance: Decimal,
}

impl From<TreasuryAccountRow> for TreasuryAccountResponse {
    fn from(row: TreasuryAccountRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            account_type: row.account_type,
            currency_code: row.currency_code.trim().to_owned(),
            chart_account_id: row.chart_account_id,
            bank_name: row.bank_name,
            status: row.status,
            balance: decimal_string(row.balance),
            ledger_balance: decimal_string(row.ledger_balance),
        }
    }
}

#[derive(Debug, Deserialize)]
struct BalanceFilter {
    direction: String,
}

#[derive(Debug, Serialize, FromRow)]
struct OpenBalanceResponse {
    document_id: Uuid,
    document_number: String,
    document_type: String,
    direction: String,
    third_party_id: Uuid,
    third_party_name: String,
    issued_on: NaiveDate,
    due_on: Option<NaiveDate>,
    accounting_date: NaiveDate,
    currency_code: String,
    exchange_rate: String,
    original_amount: String,
    balance: String,
    status: String,
    control_account_id: Uuid,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CreateTreasuryTransactionRequest {
    idempotency_key: String,
    transaction_type: String,
    period_id: Uuid,
    transaction_date: NaiveDate,
    treasury_account_id: Uuid,
    destination_account_id: Option<Uuid>,
    third_party_id: Option<Uuid>,
    reference: Option<String>,
    description: String,
    amount: String,
    exchange_rate: String,
    #[serde(default)]
    applications: Vec<TreasuryApplicationRequest>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TreasuryApplicationRequest {
    document_id: Uuid,
    amount: String,
}

#[derive(Debug, Deserialize)]
struct TransactionDateFilter {
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
}

#[derive(Debug, Serialize)]
struct TreasuryTransactionResponse {
    id: Uuid,
    transaction_type: String,
    period_id: Uuid,
    transaction_date: NaiveDate,
    treasury_account_id: Uuid,
    destination_account_id: Option<Uuid>,
    third_party_id: Option<Uuid>,
    currency_code: String,
    exchange_rate: String,
    amount: String,
    functional_amount: String,
    reference: Option<String>,
    description: String,
    status: &'static str,
    journal_entry_id: Uuid,
    applications: Vec<TreasuryApplicationResponse>,
}

#[derive(Debug, Serialize)]
struct TreasuryApplicationResponse {
    document_id: Uuid,
    amount: String,
    functional_amount: String,
}

#[derive(Debug, FromRow)]
struct TreasuryTransactionRow {
    id: Uuid,
    transaction_type: String,
    period_id: Uuid,
    transaction_date: NaiveDate,
    treasury_account_id: Uuid,
    destination_account_id: Option<Uuid>,
    third_party_id: Option<Uuid>,
    currency_code: String,
    exchange_rate: Decimal,
    amount: Decimal,
    functional_amount: Decimal,
    reference: Option<String>,
    description: String,
    journal_entry_id: Uuid,
}

#[derive(Debug, FromRow)]
struct ApplicationRow {
    document_id: Uuid,
    amount: Decimal,
    functional_amount: Decimal,
}

#[derive(Debug, FromRow)]
struct DocumentBalanceRow {
    direction: String,
    balance: Decimal,
    status: String,
    document_type: String,
    document_status: String,
    third_party_id: Uuid,
    currency_code: String,
    exchange_rate: Decimal,
    control_account_id: Uuid,
}

#[derive(Debug, FromRow)]
struct AccountPostingRow {
    id: Uuid,
    currency_code: String,
    chart_account_id: Uuid,
    status: String,
}

async fn list_treasury_accounts(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<Vec<TreasuryAccountResponse>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.treasury.view",
    )
    .await?;
    let rows = sqlx::query_as::<_, TreasuryAccountRow>(
        "SELECT a.id, a.name, a.account_type, a.currency_code, a.chart_account_id, a.bank_name, a.status, \
                COALESCE((SELECT sum(CASE \
                    WHEN t.transaction_type = 'receipt' THEN t.amount \
                    WHEN t.transaction_type = 'transfer' AND t.destination_account_id = a.id THEN t.amount \
                    ELSE -t.amount END) \
                    FROM treasury_transactions t \
                    WHERE t.company_id = a.company_id \
                      AND (t.treasury_account_id = a.id OR t.destination_account_id = a.id)), 0) AS balance, \
                COALESCE((SELECT sum(l.debit - l.credit) \
                    FROM journal_entry_lines l JOIN journal_entries j \
                      ON j.company_id = l.company_id AND j.id = l.journal_entry_id \
                    WHERE l.company_id = a.company_id AND l.account_id = a.chart_account_id \
                      AND j.status IN ('posted', 'reversed')), 0) AS ledger_balance \
         FROM treasury_accounts a WHERE a.company_id = $1 ORDER BY a.name, a.id",
    )
    .bind(company_id)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

async fn create_treasury_account(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(request): Json<CreateTreasuryAccountRequest>,
) -> Result<(axum::http::StatusCode, Json<TreasuryAccountResponse>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.treasury.manage",
    )
    .await?;
    let name = validate_text(&request.name, 200, "Treasury account name is invalid.")?;
    let account_type = match request.account_type.as_str() {
        "bank" | "cash" => request.account_type.as_str(),
        _ => return Err(ApiError::Validation("Treasury account type is invalid.")),
    };
    let currency_code = request.currency_code.trim().to_ascii_uppercase();
    if currency_code.len() != 3
        || !currency_code
            .chars()
            .all(|character| character.is_ascii_uppercase())
    {
        return Err(ApiError::Validation("Treasury currency is invalid."));
    }
    let bank_name = match (account_type, request.bank_name.as_deref()) {
        ("bank", Some(value)) => Some(validate_text(value, 200, "Bank name is invalid.")?),
        ("bank", None) => {
            return Err(ApiError::Validation(
                "Bank name is required for bank accounts.",
            ));
        }
        ("cash", None) => None,
        ("cash", Some(_)) => {
            return Err(ApiError::Validation(
                "Cash accounts cannot have a bank name.",
            ));
        }
        _ => return Err(ApiError::Internal),
    };

    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    let currency_enabled = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM company_currencies WHERE company_id = $1 AND currency_code = $2 AND enabled = TRUE)",
    )
    .bind(company_id)
    .bind(&currency_code)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    if !currency_enabled {
        return Err(ApiError::Validation(
            "Treasury currency is not enabled for this company.",
        ));
    }
    let account_is_valid = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM chart_accounts \
         WHERE company_id = $1 AND id = $2 AND account_class = 'asset' \
           AND normal_balance = 'debit' AND status = 'active' AND allows_posting = TRUE)",
    )
    .bind(company_id)
    .bind(request.chart_account_id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    if !account_is_valid {
        return Err(ApiError::Validation(
            "Treasury must be linked to an active, postable debit asset account in this company.",
        ));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO treasury_accounts (id, company_id, name, account_type, currency_code, chart_account_id, bank_name, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(company_id)
    .bind(name)
    .bind(account_type)
    .bind(&currency_code)
    .bind(request.chart_account_id)
    .bind(bank_name)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "treasury_account.created",
        "treasury_account",
        Some(id.to_string()),
        json!({"account_type": account_type, "currency_code": currency_code}),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;
    let row = fetch_treasury_account(state.pool(), company_id, id)
        .await?
        .ok_or(ApiError::Internal)?;
    Ok((axum::http::StatusCode::CREATED, Json(row.into())))
}

async fn list_open_balances(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Query(filter): Query<BalanceFilter>,
) -> Result<Json<Vec<OpenBalanceResponse>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.treasury.view",
    )
    .await?;
    if !matches!(filter.direction.as_str(), "receivable" | "payable") {
        return Err(ApiError::Validation("Balance direction is invalid."));
    }
    let rows = sqlx::query_as::<_, OpenBalanceResponse>(
        "SELECT d.id AS document_id, d.document_number, d.document_type, b.direction, \
                d.third_party_id, p.display_name AS third_party_name, d.issued_on, d.due_on, \
                d.accounting_date, d.currency_code, d.exchange_rate::text AS exchange_rate, \
                b.original_amount::text AS original_amount, \
                b.balance::text AS balance, b.status, d.control_account_id \
         FROM commercial_document_balances b \
         JOIN commercial_documents d ON d.company_id = b.company_id AND d.id = b.document_id \
         JOIN third_parties p ON p.company_id = d.company_id AND p.id = d.third_party_id \
         WHERE b.company_id = $1 AND b.direction = $2 AND b.balance > 0 \
           AND b.status IN ('open', 'partial') AND d.status = 'posted' \
         ORDER BY d.due_on NULLS LAST, d.accounting_date, d.document_number",
    )
    .bind(company_id)
    .bind(&filter.direction)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    Ok(Json(rows))
}

async fn list_treasury_transactions(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Query(filter): Query<TransactionDateFilter>,
) -> Result<Json<Vec<TreasuryTransactionResponse>>, ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.treasury.view",
    )
    .await?;
    if matches!((filter.from, filter.to), (Some(from), Some(to)) if from > to) {
        return Err(ApiError::Validation("Transaction date range is invalid."));
    }
    let rows = sqlx::query_as::<_, TreasuryTransactionRow>(
        "SELECT t.id, t.transaction_type, t.accounting_period_id AS period_id, t.transaction_date, \
                t.treasury_account_id, t.destination_account_id, t.third_party_id, t.currency_code, \
                t.exchange_rate, t.amount, t.functional_amount, t.reference, t.description, \
                j.id AS journal_entry_id \
         FROM treasury_transactions t \
         JOIN journal_entries j ON j.company_id = t.company_id AND j.source_treasury_transaction_id = t.id \
         WHERE t.company_id = $1 AND ($2::date IS NULL OR t.transaction_date >= $2) \
           AND ($3::date IS NULL OR t.transaction_date <= $3) \
         ORDER BY t.transaction_date DESC, t.created_at DESC LIMIT 500",
    )
    .bind(company_id)
    .bind(filter.from)
    .bind(filter.to)
    .fetch_all(state.pool())
    .await
    .map_err(database_error)?;
    let mut responses = Vec::with_capacity(rows.len());
    for row in rows {
        let mut connection = state.pool().acquire().await.map_err(database_error)?;
        responses.push(fetch_transaction_response(&mut connection, company_id, row.id).await?);
    }
    Ok(Json(responses))
}

async fn create_treasury_transaction(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Json(request): Json<CreateTreasuryTransactionRequest>,
) -> Result<(axum::http::StatusCode, Json<TreasuryTransactionResponse>), ApiError> {
    require_company_permission(
        state.pool(),
        &principal,
        company_id,
        "company.treasury.manage",
    )
    .await?;
    let idempotency_key = validate_idempotency_key(&request.idempotency_key)?;
    let description = validate_text(
        &request.description,
        500,
        "Transaction description is invalid.",
    )?;
    let reference = request
        .reference
        .as_deref()
        .map(|value| validate_text(value, 100, "Transaction reference is invalid."))
        .transpose()?;
    let amount = parse_decimal(&request.amount)?;
    let exchange_rate = parse_decimal(&request.exchange_rate)?;
    if amount <= Decimal::ZERO || exchange_rate <= Decimal::ZERO {
        return Err(ApiError::Validation(
            "Transaction amount and exchange rate must be positive.",
        ));
    }
    let payload_hash = hash_json(&request)?;
    let mut transaction = state.pool().begin().await.map_err(database_error)?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("{company_id}:{idempotency_key}"))
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;

    if let Some((existing_id, existing_hash)) = sqlx::query_as::<_, (Uuid, Vec<u8>)>(
        "SELECT id, payload_hash FROM treasury_transactions WHERE company_id = $1 AND idempotency_key = $2 FOR UPDATE",
    )
    .bind(company_id)
    .bind(&idempotency_key)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    {
        if existing_hash != payload_hash {
            return Err(ApiError::Conflict);
        }
        let response = fetch_transaction_response(&mut *transaction, company_id, existing_id).await?;
        transaction.commit().await.map_err(database_error)?;
        return Ok((axum::http::StatusCode::OK, Json(response)));
    }

    validate_open_period(
        &mut transaction,
        company_id,
        request.period_id,
        request.transaction_date,
    )
    .await?;
    let functional_currency = sqlx::query_scalar::<_, Option<String>>(
        "SELECT functional_currency_code FROM companies WHERE id = $1 AND organization_id = $2",
    )
    .bind(company_id)
    .bind(principal.organization_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .flatten()
    .ok_or(ApiError::Validation(
        "Company functional currency is not configured.",
    ))?;
    let source_account =
        fetch_account_for_posting(&mut transaction, company_id, request.treasury_account_id)
            .await?;
    validate_exchange_rate(
        &source_account.currency_code,
        &functional_currency,
        exchange_rate,
    )?;

    let (third_party_id, destination_account, applications, functional_amount, journal_lines) =
        match request.transaction_type.as_str() {
            "receipt" | "payment" => {
                if request.destination_account_id.is_some() || request.third_party_id.is_none() {
                    return Err(ApiError::Validation(
                        "Receipts and payments require a third party and cannot specify a destination account.",
                    ));
                }
                let expected_direction = if request.transaction_type == "receipt" {
                    "receivable"
                } else {
                    "payable"
                };
                let third_party_id = request.third_party_id.ok_or(ApiError::Internal)?;
                validate_third_party_role(
                    &mut transaction,
                    company_id,
                    third_party_id,
                    if expected_direction == "receivable" {
                        "customer"
                    } else {
                        "supplier"
                    },
                )
                .await?;
                let (prepared_applications, functional_total, lines) = prepare_applications(
                    &mut transaction,
                    company_id,
                    third_party_id,
                    expected_direction,
                    source_account.chart_account_id,
                    &source_account.currency_code,
                    exchange_rate,
                    amount,
                    &request.applications,
                    request.transaction_type == "receipt",
                )
                .await?;
                (
                    Some(third_party_id),
                    None,
                    prepared_applications,
                    functional_total,
                    lines,
                )
            }
            "transfer" => {
                if request.third_party_id.is_some() || !request.applications.is_empty() {
                    return Err(ApiError::Validation(
                        "Transfers cannot have a third party or document applications.",
                    ));
                }
                let destination_id = request.destination_account_id.ok_or(ApiError::Validation(
                    "A transfer requires a destination account.",
                ))?;
                let destination =
                    fetch_account_for_posting(&mut transaction, company_id, destination_id).await?;
                if destination_id == request.treasury_account_id
                    || destination.currency_code != source_account.currency_code
                {
                    return Err(ApiError::Validation(
                        "Transfer accounts must be different and use the same currency.",
                    ));
                }
                let functional_amount = checked_product(amount, exchange_rate)?;
                let lines = vec![
                    JournalLine {
                        account_id: destination.chart_account_id,
                        debit: functional_amount,
                        credit: Decimal::ZERO,
                        description: "Treasury transfer received".to_owned(),
                    },
                    JournalLine {
                        account_id: source_account.chart_account_id,
                        debit: Decimal::ZERO,
                        credit: functional_amount,
                        description: "Treasury transfer sent".to_owned(),
                    },
                ];
                (
                    None,
                    Some(destination),
                    Vec::new(),
                    functional_amount,
                    lines,
                )
            }
            _ => {
                return Err(ApiError::Validation(
                    "Treasury transaction type is invalid.",
                ));
            }
        };

    if journal_lines.len() < 2 || journal_lines.len() > 200 {
        return Err(ApiError::Validation(
            "Transaction does not produce valid journal lines.",
        ));
    }
    validate_posting_accounts(&mut transaction, company_id, &journal_lines).await?;

    let transaction_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO treasury_transactions \
         (id, organization_id, company_id, transaction_type, accounting_period_id, transaction_date, \
          treasury_account_id, destination_account_id, third_party_id, currency_code, exchange_rate, \
          amount, functional_amount, reference, description, idempotency_key, payload_hash, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)",
    )
    .bind(transaction_id)
    .bind(principal.organization_id)
    .bind(company_id)
    .bind(&request.transaction_type)
    .bind(request.period_id)
    .bind(request.transaction_date)
    .bind(request.treasury_account_id)
    .bind(destination_account.as_ref().map(|account| account.id))
    .bind(third_party_id)
    .bind(&source_account.currency_code)
    .bind(exchange_rate)
    .bind(amount)
    .bind(functional_amount)
    .bind(&reference)
    .bind(&description)
    .bind(&idempotency_key)
    .bind(&payload_hash)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;

    for application in &applications {
        sqlx::query(
            "INSERT INTO treasury_transaction_applications (company_id, transaction_id, document_id, amount, functional_amount) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(company_id)
        .bind(transaction_id)
        .bind(application.document_id)
        .bind(application.amount)
        .bind(application.functional_amount)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
        sqlx::query(
            "UPDATE commercial_document_balances \
             SET balance = balance - $3, status = CASE WHEN balance = $3 THEN 'settled' ELSE 'partial' END \
             WHERE company_id = $1 AND document_id = $2",
        )
        .bind(company_id)
        .bind(application.document_id)
        .bind(application.amount)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    }

    let journal_entry_id = Uuid::new_v4();
    let journal_hash = Sha256::digest(format!("treasury:{transaction_id}")).to_vec();
    sqlx::query(
        "INSERT INTO journal_entries \
         (id, organization_id, company_id, accounting_period_id, entry_date, reference, description, \
          idempotency_key, payload_hash, source_treasury_transaction_id, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(journal_entry_id)
    .bind(principal.organization_id)
    .bind(company_id)
    .bind(request.period_id)
    .bind(request.transaction_date)
    .bind(&reference)
    .bind(format!("Treasury {}", request.transaction_type))
    .bind(format!("treasury-{transaction_id}"))
    .bind(journal_hash.as_slice())
    .bind(transaction_id)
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
        .bind(journal_entry_id)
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
        "UPDATE journal_entries SET status = 'posted', posted_by = $3, posted_at = now() \
         WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(journal_entry_id)
    .bind(principal.user_id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "treasury_transaction.posted",
        "treasury_transaction",
        Some(transaction_id.to_string()),
        json!({"journal_entry_id": journal_entry_id, "transaction_type": request.transaction_type, "amount": amount}),
    )
    .await
    .map_err(database_error)?;

    let response =
        fetch_transaction_response(&mut *transaction, company_id, transaction_id).await?;
    transaction.commit().await.map_err(database_error)?;
    Ok((axum::http::StatusCode::CREATED, Json(response)))
}

#[derive(Debug)]
struct PreparedApplication {
    document_id: Uuid,
    amount: Decimal,
    functional_amount: Decimal,
}

#[derive(Debug)]
struct JournalLine {
    account_id: Uuid,
    debit: Decimal,
    credit: Decimal,
    description: String,
}

async fn prepare_applications(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    third_party_id: Uuid,
    expected_direction: &str,
    treasury_account_id: Uuid,
    currency_code: &str,
    exchange_rate: Decimal,
    total_amount: Decimal,
    requested: &[TreasuryApplicationRequest],
    receipt: bool,
) -> Result<(Vec<PreparedApplication>, Decimal, Vec<JournalLine>), ApiError> {
    if requested.is_empty() || requested.len() > 200 {
        return Err(ApiError::Validation(
            "Receipts and payments must be applied to between one and 200 open documents.",
        ));
    }
    let mut document_ids = requested
        .iter()
        .map(|application| application.document_id)
        .collect::<Vec<_>>();
    document_ids.sort_unstable();
    document_ids.dedup();
    if document_ids.len() != requested.len() {
        return Err(ApiError::Validation(
            "A document can only be applied once per transaction.",
        ));
    }
    let mut ordered = requested.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|application| application.document_id);
    let mut prepared = Vec::with_capacity(ordered.len());
    let mut applied_total = Decimal::ZERO;
    let mut functional_total = Decimal::ZERO;
    let mut lines = BTreeMap::<Uuid, (Decimal, Decimal, String)>::new();

    for application in ordered {
        let amount = parse_decimal(&application.amount)?;
        if amount <= Decimal::ZERO {
            return Err(ApiError::Validation(
                "Application amounts must be positive.",
            ));
        }
        let document = sqlx::query_as::<_, DocumentBalanceRow>(
            "SELECT b.direction, b.balance, b.status, d.document_type, d.status AS document_status, \
                    d.third_party_id, d.currency_code, d.exchange_rate, d.control_account_id \
             FROM commercial_document_balances b \
             JOIN commercial_documents d ON d.company_id = b.company_id AND d.id = b.document_id \
             WHERE b.company_id = $1 AND b.document_id = $2 FOR UPDATE OF b, d",
        )
        .bind(company_id)
        .bind(application.document_id)
        .fetch_optional(&mut **transaction)
        .await
        .map_err(database_error)?
        .ok_or(ApiError::Validation("Applied document is not open in this company."))?;
        let document_direction = match document.document_type.as_str() {
            "purchase_invoice" | "purchase_debit_note" => "payable",
            "sales_invoice" | "sales_debit_note" => "receivable",
            _ => return Err(ApiError::Conflict),
        };
        if document.direction != expected_direction
            || document_direction != expected_direction
            || document.status == "settled"
            || document.status == "void"
            || document.document_status != "posted"
            || document.third_party_id != third_party_id
        {
            return Err(ApiError::Conflict);
        }
        if document.currency_code.trim() != currency_code || document.exchange_rate != exchange_rate
        {
            return Err(ApiError::Validation(
                "Payment currency and exchange rate must match every applied document; currency revaluation is not part of this phase.",
            ));
        }
        if amount > document.balance {
            return Err(ApiError::Conflict);
        }
        let functional_amount = checked_product(amount, document.exchange_rate)?;
        applied_total = checked_sum(applied_total, amount)?;
        functional_total = checked_sum(functional_total, functional_amount)?;
        let entry = lines.entry(document.control_account_id).or_insert((
            Decimal::ZERO,
            Decimal::ZERO,
            if receipt {
                "Accounts receivable settlement".to_owned()
            } else {
                "Accounts payable settlement".to_owned()
            },
        ));
        if receipt {
            entry.1 = checked_sum(entry.1, functional_amount)?;
        } else {
            entry.0 = checked_sum(entry.0, functional_amount)?;
        }
        prepared.push(PreparedApplication {
            document_id: application.document_id,
            amount,
            functional_amount,
        });
    }
    if applied_total != total_amount {
        return Err(ApiError::Validation(
            "Transaction amount must equal the total applied to documents.",
        ));
    }
    if functional_total != checked_product(total_amount, exchange_rate)? {
        return Err(ApiError::Validation(
            "Transaction functional amount does not reconcile with the applied documents.",
        ));
    }

    if lines.contains_key(&treasury_account_id) {
        return Err(ApiError::Validation(
            "Treasury accounts must use a separate ledger account from receivable and payable controls.",
        ));
    }
    let mut result = lines
        .into_iter()
        .map(|(account_id, (debit, credit, description))| JournalLine {
            account_id,
            debit,
            credit,
            description,
        })
        .collect::<Vec<_>>();
    result.push(JournalLine {
        account_id: treasury_account_id,
        debit: if receipt {
            functional_total
        } else {
            Decimal::ZERO
        },
        credit: if receipt {
            Decimal::ZERO
        } else {
            functional_total
        },
        description: if receipt {
            "Treasury receipt".to_owned()
        } else {
            "Treasury payment".to_owned()
        },
    });
    Ok((prepared, functional_total, result))
}

async fn fetch_treasury_account(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    account_id: Uuid,
) -> Result<Option<TreasuryAccountRow>, ApiError> {
    sqlx::query_as::<_, TreasuryAccountRow>(
        "SELECT a.id, a.name, a.account_type, a.currency_code, a.chart_account_id, a.bank_name, a.status, \
                COALESCE((SELECT sum(CASE \
                    WHEN t.transaction_type = 'receipt' THEN t.amount \
                    WHEN t.transaction_type = 'transfer' AND t.destination_account_id = a.id THEN t.amount \
                    ELSE -t.amount END) \
                    FROM treasury_transactions t \
                    WHERE t.company_id = a.company_id \
                      AND (t.treasury_account_id = a.id OR t.destination_account_id = a.id)), 0) AS balance, \
                COALESCE((SELECT sum(l.debit - l.credit) \
                    FROM journal_entry_lines l JOIN journal_entries j \
                      ON j.company_id = l.company_id AND j.id = l.journal_entry_id \
                    WHERE l.company_id = a.company_id AND l.account_id = a.chart_account_id \
                      AND j.status IN ('posted', 'reversed')), 0) AS ledger_balance \
         FROM treasury_accounts a WHERE a.company_id = $1 AND a.id = $2",
    )
    .bind(company_id)
    .bind(account_id)
    .fetch_optional(pool)
    .await
    .map_err(database_error)
}

async fn fetch_transaction_response(
    executor: &mut sqlx::PgConnection,
    company_id: Uuid,
    transaction_id: Uuid,
) -> Result<TreasuryTransactionResponse, ApiError> {
    let row = sqlx::query_as::<_, TreasuryTransactionRow>(
        "SELECT t.id, t.transaction_type, t.accounting_period_id AS period_id, t.transaction_date, \
                t.treasury_account_id, t.destination_account_id, t.third_party_id, t.currency_code, \
                t.exchange_rate, t.amount, t.functional_amount, t.reference, t.description, j.id AS journal_entry_id \
         FROM treasury_transactions t \
         JOIN journal_entries j ON j.company_id = t.company_id AND j.source_treasury_transaction_id = t.id \
         WHERE t.company_id = $1 AND t.id = $2",
    )
    .bind(company_id)
    .bind(transaction_id)
    .fetch_optional(&mut *executor)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    let applications = sqlx::query_as::<_, ApplicationRow>(
        "SELECT document_id, amount, functional_amount FROM treasury_transaction_applications \
         WHERE company_id = $1 AND transaction_id = $2 ORDER BY document_id",
    )
    .bind(company_id)
    .bind(transaction_id)
    .fetch_all(&mut *executor)
    .await
    .map_err(database_error)?
    .into_iter()
    .map(|application| TreasuryApplicationResponse {
        document_id: application.document_id,
        amount: decimal_string(application.amount),
        functional_amount: decimal_string(application.functional_amount),
    })
    .collect();
    Ok(TreasuryTransactionResponse {
        id: row.id,
        transaction_type: row.transaction_type,
        period_id: row.period_id,
        transaction_date: row.transaction_date,
        treasury_account_id: row.treasury_account_id,
        destination_account_id: row.destination_account_id,
        third_party_id: row.third_party_id,
        currency_code: row.currency_code.trim().to_owned(),
        exchange_rate: decimal_string(row.exchange_rate),
        amount: decimal_string(row.amount),
        functional_amount: decimal_string(row.functional_amount),
        reference: row.reference,
        description: row.description,
        status: "posted",
        journal_entry_id: row.journal_entry_id,
        applications,
    })
}

async fn fetch_account_for_posting(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    account_id: Uuid,
) -> Result<AccountPostingRow, ApiError> {
    let account = sqlx::query_as::<_, AccountPostingRow>(
        "SELECT a.id, a.currency_code, a.chart_account_id, a.status \
         FROM treasury_accounts a WHERE a.company_id = $1 AND a.id = $2 FOR SHARE",
    )
    .bind(company_id)
    .bind(account_id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::Validation(
        "Treasury account is invalid for this company.",
    ))?;
    if account.status != "active" {
        return Err(ApiError::Conflict);
    }
    Ok(account)
}

async fn validate_third_party_role(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    third_party_id: Uuid,
    role: &str,
) -> Result<(), ApiError> {
    let has_role = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM third_party_roles WHERE company_id = $1 AND third_party_id = $2 AND role = $3)",
    )
    .bind(company_id)
    .bind(third_party_id)
    .bind(role)
    .fetch_one(&mut **transaction)
    .await
    .map_err(database_error)?;
    if !has_role {
        return Err(ApiError::Validation(
            "Third party does not have the required customer or supplier role in this company.",
        ));
    }
    Ok(())
}

async fn validate_open_period(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    period_id: Uuid,
    entry_date: NaiveDate,
) -> Result<(), ApiError> {
    let period = sqlx::query_as::<_, (String, String, NaiveDate, NaiveDate, NaiveDate, NaiveDate)>(
        "SELECT p.status, fy.status, p.start_date, p.end_date, fy.start_date, fy.end_date \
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
    if period.0 != "open" || period.1 != "open" {
        return Err(ApiError::Conflict);
    }
    if entry_date < period.2
        || entry_date > period.3
        || entry_date < period.4
        || entry_date > period.5
    {
        return Err(ApiError::Validation(
            "Transaction date must be within the selected open period.",
        ));
    }
    Ok(())
}

async fn validate_posting_accounts(
    transaction: &mut Transaction<'_, Postgres>,
    company_id: Uuid,
    lines: &[JournalLine],
) -> Result<(), ApiError> {
    let mut account_ids = lines.iter().map(|line| line.account_id).collect::<Vec<_>>();
    account_ids.sort_unstable();
    account_ids.dedup();
    let valid_ids = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM chart_accounts WHERE company_id = $1 AND id = ANY($2) \
         AND status = 'active' AND allows_posting = TRUE ORDER BY id FOR SHARE",
    )
    .bind(company_id)
    .bind(&account_ids)
    .fetch_all(&mut **transaction)
    .await
    .map_err(database_error)?;
    if valid_ids.len() != account_ids.len() {
        return Err(ApiError::Validation(
            "Every treasury journal account must be active, postable, and belong to this company.",
        ));
    }
    let debit_total = lines
        .iter()
        .try_fold(Decimal::ZERO, |sum, line| sum.checked_add(line.debit));
    let credit_total = lines
        .iter()
        .try_fold(Decimal::ZERO, |sum, line| sum.checked_add(line.credit));
    if debit_total.is_none() || debit_total != credit_total || debit_total == Some(Decimal::ZERO) {
        return Err(ApiError::Validation("Treasury journal entry must balance."));
    }
    Ok(())
}

fn validate_exchange_rate(
    currency_code: &str,
    functional_currency: &str,
    exchange_rate: Decimal,
) -> Result<(), ApiError> {
    if currency_code.trim() == functional_currency.trim() && exchange_rate != Decimal::ONE {
        return Err(ApiError::Validation(
            "Functional-currency treasury transactions must use an exchange rate of 1.",
        ));
    }
    Ok(())
}

fn validate_idempotency_key(value: &str) -> Result<String, ApiError> {
    let value = value.trim();
    if value.is_empty() || value.len() > 100 || value.chars().any(char::is_whitespace) {
        return Err(ApiError::Validation("Idempotency key is invalid."));
    }
    Ok(value.to_owned())
}

fn validate_text<'a>(
    value: &'a str,
    max_length: usize,
    message: &'static str,
) -> Result<&'a str, ApiError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed != value || value.chars().count() > max_length {
        return Err(ApiError::Validation(message));
    }
    Ok(value)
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
        "Transaction total exceeds supported precision.",
    ))?;
    validate_amount(value)?;
    Ok(value)
}

fn checked_product(left: Decimal, right: Decimal) -> Result<Decimal, ApiError> {
    let value = left.checked_mul(right).ok_or(ApiError::Validation(
        "Functional amount exceeds supported precision.",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_application_totals_and_functional_amounts_are_exact() {
        let first = parse_decimal("0.1").unwrap();
        let second = parse_decimal("0.2").unwrap();
        let total = checked_sum(first, second).unwrap();
        assert_eq!(total, Decimal::from_str("0.3").unwrap());

        let functional =
            checked_product(parse_decimal("75").unwrap(), parse_decimal("1.25").unwrap()).unwrap();
        assert_eq!(functional, Decimal::from_str("93.75").unwrap());
    }

    #[test]
    fn decimal_amounts_reject_negative_values_and_excess_scale() {
        assert!(parse_decimal("-1").is_err());
        assert!(parse_decimal("0.000000001").is_err());
        assert!(parse_decimal("1.00000000").is_ok());
    }
}
