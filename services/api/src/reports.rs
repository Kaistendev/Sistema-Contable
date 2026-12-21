use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::{Extension, Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    ApiState,
    auth::AuthPrincipal,
    error::ApiError,
    platform::{database_error, require_company_permission, write_audit_event},
};

const REPORT_VERSION: &str = "1.0";
const REVENUE_CLASSES: &[&str] = &["revenue", "income", "other_income"];
const EXPENSE_CLASSES: &[&str] = &[
    "expense",
    "expenses",
    "cost",
    "cost_of_sales",
    "other_expense",
];
const BALANCE_SHEET_CLASSES: &[&str] = &["asset", "liability", "equity"];

#[derive(Debug, Deserialize)]
pub struct FinancialReportFilter {
    pub statement: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
}

#[derive(Debug, Serialize)]
pub struct FinancialReportResponse {
    pub id: Uuid,
    pub report_type: String,
    pub parameters: Value,
    pub report_version: String,
    pub currency_code: Option<String>,
    pub generated_by: Uuid,
    pub generated_at: DateTime<Utc>,
    pub totals: Value,
    pub lines: Vec<FinancialStatementLine>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct FinancialStatementLine {
    pub account_id: Option<Uuid>,
    pub code: String,
    pub name: String,
    pub account_class: String,
    pub debit_total: String,
    pub credit_total: String,
    pub net_amount: String,
    pub source_journal_entry_ids: Vec<Uuid>,
    pub source_document_ids: Vec<Uuid>,
    pub source_treasury_transaction_ids: Vec<Uuid>,
    pub source_entries: Vec<FinancialReportSource>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FinancialReportSource {
    pub journal_entry_id: Uuid,
    pub source_document_id: Option<Uuid>,
    pub source_treasury_transaction_id: Option<Uuid>,
}

#[derive(Debug, FromRow)]
struct FinancialStatementRow {
    account_id: Uuid,
    code: String,
    name: String,
    account_class: String,
    normal_balance: String,
    debit_total: Decimal,
    credit_total: Decimal,
}

#[derive(Debug, FromRow)]
struct FinancialReportSourceRow {
    account_id: Uuid,
    journal_entry_id: Uuid,
    source_document_id: Option<Uuid>,
    source_treasury_transaction_id: Option<Uuid>,
}

#[derive(Debug, FromRow)]
struct FinancialReportDbRow {
    id: Uuid,
    report_type: String,
    parameters: Value,
    report_version: String,
    currency_code: Option<String>,
    generated_by: Uuid,
    generated_at: DateTime<Utc>,
    results: Value,
}

impl TryFrom<FinancialReportDbRow> for FinancialReportResponse {
    type Error = ApiError;

    fn try_from(row: FinancialReportDbRow) -> Result<Self, Self::Error> {
        let lines = serde_json::from_value(
            row.results
                .get("lines")
                .cloned()
                .ok_or(ApiError::Internal)?,
        )
        .map_err(|_| ApiError::Internal)?;
        let totals = row
            .results
            .get("totals")
            .cloned()
            .ok_or(ApiError::Internal)?;
        Ok(Self {
            id: row.id,
            report_type: row.report_type,
            parameters: row.parameters,
            report_version: row.report_version,
            currency_code: row.currency_code,
            generated_by: row.generated_by,
            generated_at: row.generated_at,
            totals,
            lines,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatementType {
    IncomeStatement,
    BalanceSheet,
}

impl StatementType {
    fn parse(value: &str) -> Result<Self, ApiError> {
        match value {
            "income_statement" => Ok(Self::IncomeStatement),
            "balance_sheet" => Ok(Self::BalanceSheet),
            _ => Err(ApiError::Validation("Financial statement type is invalid.")),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::IncomeStatement => "income_statement",
            Self::BalanceSheet => "balance_sheet",
        }
    }

    fn account_classes(self) -> Vec<String> {
        match self {
            Self::IncomeStatement => REVENUE_CLASSES
                .iter()
                .chain(EXPENSE_CLASSES)
                .map(|class| (*class).to_owned())
                .collect(),
            Self::BalanceSheet => BALANCE_SHEET_CLASSES
                .iter()
                .chain(REVENUE_CLASSES)
                .chain(EXPENSE_CLASSES)
                .map(|class| (*class).to_owned())
                .collect(),
        }
    }

    fn activity_from(self, from: NaiveDate) -> Option<NaiveDate> {
        (self == Self::IncomeStatement).then_some(from)
    }

    fn basis(self) -> &'static str {
        match self {
            Self::IncomeStatement => "period_activity",
            Self::BalanceSheet => "cumulative_as_of_to_date",
        }
    }
}

pub fn routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/api/v1/companies/{company_id}/financial-statements",
            get(financial_statement),
        )
        .route(
            "/api/v1/companies/{company_id}/financial-statements/export.csv",
            get(export_financial_statement_csv),
        )
        .route(
            "/api/v1/companies/{company_id}/financial-reports/{report_id}",
            get(get_financial_report),
        )
}

async fn financial_statement(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Query(filter): Query<FinancialReportFilter>,
) -> Result<Json<FinancialReportResponse>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.reports.view")
        .await?;
    let response = create_report_run(state.pool(), &principal, company_id, filter, "json").await?;
    Ok(Json(response))
}

async fn export_financial_statement_csv(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path(company_id): Path<Uuid>,
    Query(filter): Query<FinancialReportFilter>,
) -> Result<Response, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.reports.view")
        .await?;
    let report = create_report_run(state.pool(), &principal, company_id, filter, "csv").await?;
    let csv = report_csv(&report);
    let mut response = csv.into_response();
    *response.status_mut() = StatusCode::OK;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        "text/csv; charset=utf-8"
            .parse()
            .map_err(|_| ApiError::Internal)?,
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        format!("attachment; filename=financial-report-{}.csv", report.id)
            .parse()
            .map_err(|_| ApiError::Internal)?,
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        "no-store".parse().map_err(|_| ApiError::Internal)?,
    );
    Ok(response)
}

async fn get_financial_report(
    State(state): State<ApiState>,
    Extension(principal): Extension<AuthPrincipal>,
    Path((company_id, report_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<FinancialReportResponse>, ApiError> {
    require_company_permission(state.pool(), &principal, company_id, "company.reports.view")
        .await?;
    let row = sqlx::query_as::<_, FinancialReportDbRow>(
        "SELECT id, report_type, parameters, report_version, currency_code::text AS currency_code, \
                generated_by, generated_at, results \
         FROM financial_report_runs WHERE organization_id = $1 AND company_id = $2 AND id = $3",
    )
    .bind(principal.organization_id)
    .bind(company_id)
    .bind(report_id)
    .fetch_optional(state.pool())
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;
    Ok(Json(row.try_into()?))
}

async fn create_report_run(
    pool: &sqlx::PgPool,
    principal: &AuthPrincipal,
    company_id: Uuid,
    filter: FinancialReportFilter,
    export_format: &str,
) -> Result<FinancialReportResponse, ApiError> {
    if filter.from > filter.to {
        return Err(ApiError::Validation(
            "Financial report date range is invalid.",
        ));
    }
    let statement = StatementType::parse(&filter.statement)?;
    let from = filter.from.format("%Y-%m-%d").to_string();
    let to = filter.to.format("%Y-%m-%d").to_string();
    let parameters = json!({
        "statement": statement.as_str(),
        "from": from,
        "to": to,
        "basis": statement.basis()
    });
    let mut transaction = pool.begin().await.map_err(database_error)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    let currency_code = sqlx::query_scalar::<_, Option<String>>(
        "SELECT functional_currency_code::text FROM companies \
         WHERE organization_id = $1 AND id = $2",
    )
    .bind(principal.organization_id)
    .bind(company_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(ApiError::NotFound)?;

    let account_classes = statement.account_classes();
    let account_rows = sqlx::query_as::<_, FinancialStatementRow>(
        "SELECT a.id AS account_id, a.code, a.name, a.account_class, a.normal_balance, \
                SUM(l.debit) AS debit_total, SUM(l.credit) AS credit_total \
         FROM chart_accounts a \
         JOIN journal_entry_lines l ON l.company_id = a.company_id AND l.account_id = a.id \
         JOIN journal_entries e ON e.company_id = l.company_id AND e.id = l.journal_entry_id \
         WHERE a.company_id = $1 AND e.status IN ('posted', 'reversed') \
           AND e.entry_date <= $3 AND ($2::date IS NULL OR e.entry_date >= $2) \
           AND lower(a.account_class) = ANY($4::text[]) \
         GROUP BY a.id ORDER BY a.code",
    )
    .bind(company_id)
    .bind(statement.activity_from(filter.from))
    .bind(filter.to)
    .bind(&account_classes)
    .fetch_all(&mut *transaction)
    .await
    .map_err(database_error)?;
    let source_rows = sqlx::query_as::<_, FinancialReportSourceRow>(
        "SELECT DISTINCT a.id AS account_id, e.id AS journal_entry_id, \
                e.source_document_id, e.source_treasury_transaction_id \
         FROM chart_accounts a \
         JOIN journal_entry_lines l ON l.company_id = a.company_id AND l.account_id = a.id \
         JOIN journal_entries e ON e.company_id = l.company_id AND e.id = l.journal_entry_id \
         WHERE a.company_id = $1 AND e.status IN ('posted', 'reversed') \
           AND e.entry_date <= $3 AND ($2::date IS NULL OR e.entry_date >= $2) \
           AND lower(a.account_class) = ANY($4::text[]) \
         ORDER BY a.id, e.id",
    )
    .bind(company_id)
    .bind(statement.activity_from(filter.from))
    .bind(filter.to)
    .bind(&account_classes)
    .fetch_all(&mut *transaction)
    .await
    .map_err(database_error)?;

    let mut sources_by_account = HashMap::<Uuid, Vec<FinancialReportSource>>::new();
    for row in source_rows {
        sources_by_account
            .entry(row.account_id)
            .or_default()
            .push(FinancialReportSource {
                journal_entry_id: row.journal_entry_id,
                source_document_id: row.source_document_id,
                source_treasury_transaction_id: row.source_treasury_transaction_id,
            });
    }

    let mut lines = Vec::new();
    let mut income_sources = Vec::new();
    let mut total_revenue = Decimal::ZERO;
    let mut total_expenses = Decimal::ZERO;
    let mut total_assets = Decimal::ZERO;
    let mut total_liabilities = Decimal::ZERO;
    let mut total_equity = Decimal::ZERO;
    for row in account_rows {
        let account_class = row.account_class.to_ascii_lowercase();
        let net_amount = if is_revenue_class(&account_class) {
            let amount =
                row.credit_total
                    .checked_sub(row.debit_total)
                    .ok_or(ApiError::Validation(
                        "Financial report total exceeds supported precision.",
                    ))?;
            total_revenue = checked_add(total_revenue, amount)?;
            amount
        } else if is_expense_class(&account_class) {
            let amount =
                row.debit_total
                    .checked_sub(row.credit_total)
                    .ok_or(ApiError::Validation(
                        "Financial report total exceeds supported precision.",
                    ))?;
            total_expenses = checked_add(total_expenses, amount)?;
            amount
        } else if row.normal_balance == "debit" {
            row.debit_total
                .checked_sub(row.credit_total)
                .ok_or(ApiError::Validation(
                    "Financial report total exceeds supported precision.",
                ))?
        } else {
            row.credit_total
                .checked_sub(row.debit_total)
                .ok_or(ApiError::Validation(
                    "Financial report total exceeds supported precision.",
                ))?
        };
        if statement == StatementType::BalanceSheet {
            if account_class == "asset" {
                total_assets = checked_add(total_assets, net_amount)?;
            } else if account_class == "liability" {
                total_liabilities = checked_add(total_liabilities, net_amount)?;
            } else if account_class == "equity" {
                total_equity = checked_add(total_equity, net_amount)?;
            } else {
                income_sources.extend(
                    sources_by_account
                        .remove(&row.account_id)
                        .unwrap_or_default(),
                );
                continue;
            }
        }
        lines.push(make_line(
            Some(row.account_id),
            row.code,
            row.name,
            row.account_class,
            row.debit_total,
            row.credit_total,
            net_amount,
            sources_by_account
                .remove(&row.account_id)
                .unwrap_or_default(),
        ));
    }

    let net_income = total_revenue
        .checked_sub(total_expenses)
        .ok_or(ApiError::Validation(
            "Financial report total exceeds supported precision.",
        ))?;
    let totals =
        match statement {
            StatementType::IncomeStatement => json!({
                "total_revenue": decimal_string(total_revenue),
                "total_expenses": decimal_string(total_expenses),
                "net_income": decimal_string(net_income)
            }),
            StatementType::BalanceSheet => {
                let liabilities_and_equity =
                    checked_add(checked_add(total_liabilities, total_equity)?, net_income)?;
                let difference = total_assets.checked_sub(liabilities_and_equity).ok_or(
                    ApiError::Validation("Financial report total exceeds supported precision."),
                )?;
                if !income_sources.is_empty() || net_income != Decimal::ZERO {
                    lines.push(make_line(
                        None,
                        "CURRENT_PERIOD_RESULT".to_owned(),
                        "Resultado acumulado a la fecha".to_owned(),
                        "equity_result".to_owned(),
                        if net_income.is_sign_negative() {
                            net_income.abs()
                        } else {
                            Decimal::ZERO
                        },
                        if net_income.is_sign_positive() {
                            net_income
                        } else {
                            Decimal::ZERO
                        },
                        net_income,
                        income_sources,
                    ));
                }
                json!({
                    "total_assets": decimal_string(total_assets),
                    "total_liabilities": decimal_string(total_liabilities),
                    "total_equity": decimal_string(total_equity),
                    "current_period_result": decimal_string(net_income),
                    "liabilities_and_equity": decimal_string(liabilities_and_equity),
                    "balance_difference": decimal_string(difference)
                })
            }
        };
    lines.sort_by(|left, right| left.code.cmp(&right.code));
    let results = json!({"totals": totals, "lines": lines});
    let report_id = Uuid::new_v4();
    let generated_at = sqlx::query_scalar::<_, DateTime<Utc>>(
        "INSERT INTO financial_report_runs \
         (id, organization_id, company_id, report_type, parameters, report_version, currency_code, generated_by, results) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING generated_at",
    )
    .bind(report_id)
    .bind(principal.organization_id)
    .bind(company_id)
    .bind(statement.as_str())
    .bind(&parameters)
    .bind(REPORT_VERSION)
    .bind(&currency_code)
    .bind(principal.user_id)
    .bind(&results)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;

    for line in results["lines"].as_array().ok_or(ApiError::Internal)? {
        let line_code = line["code"].as_str().ok_or(ApiError::Internal)?;
        let account_id = line["account_id"]
            .as_str()
            .map(Uuid::parse_str)
            .transpose()
            .map_err(|_| ApiError::Internal)?;
        for source in line["source_entries"]
            .as_array()
            .ok_or(ApiError::Internal)?
        {
            sqlx::query(
                "INSERT INTO financial_report_sources \
                 (company_id, report_id, line_code, account_id, journal_entry_id, source_document_id, source_treasury_transaction_id) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(company_id)
            .bind(report_id)
            .bind(line_code)
            .bind(account_id)
            .bind(source["journal_entry_id"].as_str().and_then(|id| Uuid::parse_str(id).ok()).ok_or(ApiError::Internal)?)
            .bind(source["source_document_id"].as_str().map(Uuid::parse_str).transpose().map_err(|_| ApiError::Internal)?)
            .bind(source["source_treasury_transaction_id"].as_str().map(Uuid::parse_str).transpose().map_err(|_| ApiError::Internal)?)
            .execute(&mut *transaction)
            .await
            .map_err(database_error)?;
        }
    }
    let source_count = results["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| line["source_entries"].as_array())
        .map(Vec::len)
        .sum::<usize>();
    write_audit_event(
        &mut transaction,
        principal.organization_id,
        Some(company_id),
        Some(principal.user_id),
        "financial_report.generated",
        "financial_report",
        Some(report_id.to_string()),
        json!({
            "report_type": statement.as_str(),
            "report_version": REPORT_VERSION,
            "parameters": parameters,
            "export_format": export_format,
            "source_count": source_count
        }),
    )
    .await
    .map_err(database_error)?;
    transaction.commit().await.map_err(database_error)?;

    Ok(FinancialReportResponse {
        id: report_id,
        report_type: statement.as_str().to_owned(),
        parameters,
        report_version: REPORT_VERSION.to_owned(),
        currency_code,
        generated_by: principal.user_id,
        generated_at,
        totals: results["totals"].clone(),
        lines: serde_json::from_value(results["lines"].clone()).map_err(|_| ApiError::Internal)?,
    })
}

fn make_line(
    account_id: Option<Uuid>,
    code: String,
    name: String,
    account_class: String,
    debit_total: Decimal,
    credit_total: Decimal,
    net_amount: Decimal,
    mut source_entries: Vec<FinancialReportSource>,
) -> FinancialStatementLine {
    source_entries.sort_by_key(|source| source.journal_entry_id);
    source_entries.dedup_by_key(|source| source.journal_entry_id);
    let source_journal_entry_ids = source_entries
        .iter()
        .map(|source| source.journal_entry_id)
        .collect();
    let source_document_ids = source_entries
        .iter()
        .filter_map(|source| source.source_document_id)
        .collect();
    let source_treasury_transaction_ids = source_entries
        .iter()
        .filter_map(|source| source.source_treasury_transaction_id)
        .collect();
    FinancialStatementLine {
        account_id,
        code,
        name,
        account_class,
        debit_total: decimal_string(debit_total),
        credit_total: decimal_string(credit_total),
        net_amount: decimal_string(net_amount),
        source_journal_entry_ids,
        source_document_ids,
        source_treasury_transaction_ids,
        source_entries,
    }
}

fn is_revenue_class(class: &str) -> bool {
    REVENUE_CLASSES.contains(&class)
}

fn is_expense_class(class: &str) -> bool {
    EXPENSE_CLASSES.contains(&class)
}

fn checked_add(left: Decimal, right: Decimal) -> Result<Decimal, ApiError> {
    left.checked_add(right).ok_or(ApiError::Validation(
        "Financial report total exceeds supported precision.",
    ))
}

fn decimal_string(value: Decimal) -> String {
    value.normalize().to_string()
}

fn report_csv(report: &FinancialReportResponse) -> String {
    let mut output = String::new();
    let headers = [
        "record_type",
        "report_id",
        "report_type",
        "report_version",
        "generated_at",
        "generated_by",
        "currency_code",
        "from",
        "to",
        "account_id",
        "account_code",
        "account_name",
        "account_class",
        "debit_total",
        "credit_total",
        "net_amount",
        "source_journal_entry_ids",
        "source_document_ids",
        "source_treasury_transaction_ids",
    ];
    push_csv_row(&mut output, &headers);
    let parameters = &report.parameters;
    let metadata = [
        "metadata".to_owned(),
        report.id.to_string(),
        report.report_type.clone(),
        report.report_version.clone(),
        report.generated_at.to_rfc3339(),
        report.generated_by.to_string(),
        report.currency_code.clone().unwrap_or_default(),
        parameters["from"].as_str().unwrap_or_default().to_owned(),
        parameters["to"].as_str().unwrap_or_default().to_owned(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
    ];
    push_csv_row(&mut output, &metadata);
    for line in &report.lines {
        let fields = [
            "account".to_owned(),
            report.id.to_string(),
            report.report_type.clone(),
            report.report_version.clone(),
            report.generated_at.to_rfc3339(),
            report.generated_by.to_string(),
            report.currency_code.clone().unwrap_or_default(),
            parameters["from"].as_str().unwrap_or_default().to_owned(),
            parameters["to"].as_str().unwrap_or_default().to_owned(),
            line.account_id.map(|id| id.to_string()).unwrap_or_default(),
            line.code.clone(),
            line.name.clone(),
            line.account_class.clone(),
            line.debit_total.clone(),
            line.credit_total.clone(),
            line.net_amount.clone(),
            line.source_journal_entry_ids
                .iter()
                .map(Uuid::to_string)
                .collect::<Vec<_>>()
                .join(";"),
            line.source_document_ids
                .iter()
                .map(Uuid::to_string)
                .collect::<Vec<_>>()
                .join(";"),
            line.source_treasury_transaction_ids
                .iter()
                .map(Uuid::to_string)
                .collect::<Vec<_>>()
                .join(";"),
        ];
        push_csv_row(&mut output, &fields);
    }
    output
}

fn push_csv_row(output: &mut String, fields: &[impl AsRef<str>]) {
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        output.push('"');
        let value = field.as_ref();
        if (10..=12).contains(&index)
            && value
                .trim_start()
                .chars()
                .next()
                .is_some_and(|character| matches!(character, '=' | '+' | '-' | '@' | '\t' | '\r'))
        {
            output.push('\'');
        }
        for character in value.chars() {
            if character == '"' {
                output.push('"');
            }
            output.push(character);
        }
        output.push('"');
    }
    output.push_str("\r\n");
}

#[cfg(test)]
mod tests {
    use super::{
        FinancialReportSource, StatementType, is_expense_class, is_revenue_class, make_line,
        push_csv_row,
    };
    use rust_decimal::Decimal;
    use uuid::Uuid;

    #[test]
    fn statement_classification_is_explicit_and_versioned() {
        assert!(is_revenue_class("revenue"));
        assert!(is_expense_class("cost_of_sales"));
        assert!(!is_revenue_class("asset"));
        assert!(!is_expense_class("liability"));
        assert_eq!(
            StatementType::BalanceSheet.basis(),
            "cumulative_as_of_to_date"
        );
    }

    #[test]
    fn csv_escapes_cells_and_disarms_spreadsheet_formulas() {
        let mut output = String::new();
        push_csv_row(
            &mut output,
            &[
                "account",
                "report-id",
                "report-type",
                "1.0",
                "generated-at",
                "user-id",
                "VES",
                "2026-01-01",
                "2026-01-31",
                "account-id",
                "=1+1",
                "Income, other",
                "revenue",
            ],
        );

        assert!(output.contains("\"'=1+1\""));
        assert!(output.contains("\"Income, other\""));
    }

    #[test]
    fn report_lines_deduplicate_a_journal_source() {
        let journal_entry_id = Uuid::new_v4();
        let sources = vec![
            FinancialReportSource {
                journal_entry_id,
                source_document_id: None,
                source_treasury_transaction_id: None,
            },
            FinancialReportSource {
                journal_entry_id,
                source_document_id: None,
                source_treasury_transaction_id: None,
            },
        ];

        let line = make_line(
            None,
            "CURRENT_PERIOD_RESULT".to_owned(),
            "Resultado acumulado".to_owned(),
            "equity_result".to_owned(),
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::ZERO,
            sources,
        );

        assert_eq!(line.source_entries.len(), 1);
        assert_eq!(line.source_journal_entry_ids, vec![journal_entry_id]);
    }
}
