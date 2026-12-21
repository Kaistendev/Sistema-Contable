use chrono::{Datelike, Duration as ChronoDuration, NaiveDate};
use rust_decimal::Decimal;
use sqlx::{PgPool, Postgres, Transaction};
use thiserror::Error;
use uuid::Uuid;

use accounting_api::{hash_password, validate_password};

const PERMISSIONS: &[(&str, &str)] = &[
    ("organization.users.manage", "Manage organization users"),
    ("organization.roles.manage", "Manage organization roles"),
    (
        "organization.companies.manage",
        "Manage organization companies",
    ),
    ("company.view", "View company records"),
    (
        "company.configuration.manage",
        "Manage company configuration",
    ),
    ("company.members.manage", "Manage company memberships"),
    ("company.roles.manage", "Assign company roles"),
    ("company.currencies.manage", "Manage enabled currencies"),
    ("company.fiscal_years.manage", "Manage fiscal years"),
    ("company.periods.manage", "Manage accounting periods"),
    ("company.periods.close", "Close accounting periods"),
    ("company.periods.reopen", "Reopen accounting periods"),
    ("company.accounts.view", "View chart of accounts"),
    ("company.accounts.manage", "Manage chart of accounts"),
    (
        "company.journal_entries.view",
        "View journal entries and accounting books",
    ),
    (
        "company.journal_entries.manage",
        "Create, post, and reverse journal entries",
    ),
    (
        "company.treasury.view",
        "View treasury accounts, balances, and transactions",
    ),
    (
        "company.treasury.manage",
        "Manage treasury accounts and post treasury transactions",
    ),
    (
        "company.reports.view",
        "Generate, export, and review financial reports",
    ),
    (
        "company.assets.view",
        "View fixed assets and depreciation schedules",
    ),
    (
        "company.assets.manage",
        "Manage fixed assets and depreciation schedules",
    ),
    (
        "company.assets.approve",
        "Approve asset depreciation methodologies",
    ),
    (
        "company.labor.view",
        "View employee and labor calculation records",
    ),
    (
        "company.labor.manage",
        "Manage employees and salary history",
    ),
    (
        "company.labor.calculate",
        "Record reviewed labor calculation results",
    ),
    ("company.labor.approve", "Approve labor methodologies"),
    (
        "company.costing.view",
        "View cost structures and calculation runs",
    ),
    ("company.costing.manage", "Manage cost structures"),
    ("company.costing.calculate", "Run cost calculations"),
    ("company.costing.approve", "Approve cost methodologies"),
    (
        "company.adjustments.view",
        "View fiscal adjustments and financial reexpression",
    ),
    (
        "company.adjustments.manage",
        "Manage adjustment methodologies and source indices",
    ),
    (
        "company.adjustments.approve",
        "Approve adjustment methodologies, indices, and workpapers",
    ),
    (
        "company.adjustments.calculate",
        "Generate fiscal adjustment and reexpression runs",
    ),
    (
        "company.commercial_documents.view",
        "View commercial documents and purchase/sales books",
    ),
    (
        "company.commercial_documents.manage",
        "Create and submit commercial documents",
    ),
    (
        "company.commercial_documents.approve",
        "Approve commercial documents",
    ),
    ("company.tax_rules.view", "View tax rules"),
    ("company.tax_rules.manage", "Create tax rules"),
    ("company.tax_rules.approve", "Approve tax rules"),
    ("company.audit.view", "View company audit events"),
];

const COMPANY_ADMIN_PERMISSIONS: &[&str] = &[
    "company.view",
    "company.configuration.manage",
    "company.members.manage",
    "company.roles.manage",
    "company.currencies.manage",
    "company.fiscal_years.manage",
    "company.periods.manage",
    "company.periods.close",
    "company.periods.reopen",
    "company.accounts.view",
    "company.accounts.manage",
    "company.commercial_documents.view",
    "company.commercial_documents.manage",
    "company.commercial_documents.approve",
    "company.tax_rules.view",
    "company.tax_rules.manage",
    "company.tax_rules.approve",
    "company.journal_entries.view",
    "company.journal_entries.manage",
    "company.treasury.view",
    "company.treasury.manage",
    "company.reports.view",
    "company.assets.view",
    "company.assets.manage",
    "company.assets.approve",
    "company.labor.view",
    "company.labor.manage",
    "company.labor.calculate",
    "company.labor.approve",
    "company.costing.view",
    "company.costing.manage",
    "company.costing.calculate",
    "company.costing.approve",
    "company.adjustments.view",
    "company.adjustments.manage",
    "company.adjustments.approve",
    "company.adjustments.calculate",
    "company.audit.view",
];

const ACCOUNTANT_PERMISSIONS: &[&str] = &[
    "company.view",
    "company.accounts.view",
    "company.accounts.manage",
    "company.journal_entries.view",
    "company.journal_entries.manage",
    "company.periods.manage",
    "company.treasury.view",
    "company.treasury.manage",
    "company.commercial_documents.view",
    "company.commercial_documents.manage",
    "company.tax_rules.view",
    "company.tax_rules.manage",
    "company.reports.view",
    "company.assets.view",
    "company.assets.manage",
    "company.costing.view",
    "company.costing.manage",
    "company.costing.calculate",
    "company.adjustments.view",
    "company.adjustments.manage",
    "company.adjustments.calculate",
];

const ASSISTANT_PERMISSIONS: &[&str] = &[
    "company.view",
    "company.accounts.view",
    "company.journal_entries.view",
    "company.treasury.view",
    "company.commercial_documents.view",
    "company.tax_rules.view",
    "company.reports.view",
    "company.assets.view",
    "company.costing.view",
    "company.adjustments.view",
];
const AUDITOR_PERMISSIONS: &[&str] = &[
    "company.view",
    "company.accounts.view",
    "company.journal_entries.view",
    "company.treasury.view",
    "company.audit.view",
    "company.reports.view",
    "company.commercial_documents.view",
    "company.tax_rules.view",
    "company.assets.view",
    "company.costing.view",
    "company.adjustments.view",
];

#[derive(Debug, Error)]
pub enum BootstrapError {
    #[error("Invalid bootstrap input")]
    InvalidInput,
    #[error("The installation has already been initialized")]
    AlreadyInitialized,
    #[error("Database operation failed")]
    Database(#[from] sqlx::Error),
    #[error("Password hashing failed: {0}")]
    PasswordHash(String),
}

pub async fn bootstrap_admin(
    pool: &PgPool,
    organization_name: &str,
    email: &str,
    display_name: &str,
    password: &str,
) -> Result<(), BootstrapError> {
    bootstrap_organization(pool, organization_name, email, display_name, password, None).await
}

pub async fn seed_demo(
    pool: &PgPool,
    organization_name: &str,
    email: &str,
    display_name: &str,
    password: &str,
    company_name: &str,
) -> Result<(), BootstrapError> {
    bootstrap_organization(
        pool,
        organization_name,
        email,
        display_name,
        password,
        Some(company_name),
    )
    .await
}

async fn bootstrap_organization(
    pool: &PgPool,
    organization_name: &str,
    email: &str,
    display_name: &str,
    password: &str,
    demo_company_name: Option<&str>,
) -> Result<(), BootstrapError> {
    let organization_name = organization_name.trim();
    let display_name = display_name.trim();
    let email = email.trim().to_ascii_lowercase();
    if organization_name.is_empty()
        || display_name.is_empty()
        || demo_company_name.is_some_and(|name| name.trim().is_empty() || name.len() > 300)
        || email.len() > 254
        || !email.contains('@')
        || email.chars().any(char::is_whitespace)
        || !validate_password(password)
    {
        return Err(BootstrapError::InvalidInput);
    }

    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(795431206)")
        .execute(&mut *transaction)
        .await?;

    let initialized = sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM organizations)")
        .fetch_one(&mut *transaction)
        .await?;
    if initialized {
        return Err(BootstrapError::AlreadyInitialized);
    }

    let organization_id = Uuid::new_v4();
    let user_id = Uuid::new_v4();
    let password_hash =
        hash_password(password).map_err(|error| BootstrapError::PasswordHash(error.to_string()))?;

    sqlx::query("INSERT INTO organizations (id, name) VALUES ($1, $2)")
        .bind(organization_id)
        .bind(organization_name)
        .execute(&mut *transaction)
        .await?;
    sqlx::query(
        "INSERT INTO users (id, email, display_name, password_hash, must_change_password) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(user_id)
    .bind(email)
    .bind(display_name)
    .bind(password_hash)
    .bind(demo_company_name.is_some())
    .execute(&mut *transaction)
    .await?;
    sqlx::query("INSERT INTO organization_memberships (organization_id, user_id) VALUES ($1, $2)")
        .bind(organization_id)
        .bind(user_id)
        .execute(&mut *transaction)
        .await?;

    for (code, description) in PERMISSIONS {
        sqlx::query("INSERT INTO permissions (code, description) VALUES ($1, $2) ON CONFLICT (code) DO NOTHING")
            .bind(code)
            .bind(description)
            .execute(&mut *transaction)
            .await?;
    }

    let owner_role = create_role(
        &mut transaction,
        organization_id,
        "organization_owner",
        "Propietario de organización",
        true,
        &PERMISSIONS
            .iter()
            .map(|(code, _)| *code)
            .collect::<Vec<_>>(),
    )
    .await?;
    create_role(
        &mut transaction,
        organization_id,
        "company_admin",
        "Administrador de empresa",
        true,
        COMPANY_ADMIN_PERMISSIONS,
    )
    .await?;
    create_role(
        &mut transaction,
        organization_id,
        "accountant",
        "Contador",
        true,
        ACCOUNTANT_PERMISSIONS,
    )
    .await?;
    create_role(
        &mut transaction,
        organization_id,
        "assistant",
        "Asistente contable",
        true,
        ASSISTANT_PERMISSIONS,
    )
    .await?;
    create_role(
        &mut transaction,
        organization_id,
        "auditor",
        "Auditor de consulta",
        true,
        AUDITOR_PERMISSIONS,
    )
    .await?;

    sqlx::query(
        "INSERT INTO organization_role_assignments (organization_id, user_id, role_id, granted_by) \
         VALUES ($1, $2, $3, $2)",
    )
    .bind(organization_id)
    .bind(user_id)
    .bind(owner_role)
    .execute(&mut *transaction)
    .await?;
    sqlx::query(
        "INSERT INTO audit_events (id, organization_id, actor_user_id, action, entity_type, entity_id) \
         VALUES ($1, $2, $3, 'organization.bootstrapped', 'organization', $2)",
    )
    .bind(Uuid::new_v4())
    .bind(organization_id)
    .bind(user_id)
    .execute(&mut *transaction)
    .await?;

    if let Some(company_name) = demo_company_name {
        seed_demo_company(&mut transaction, organization_id, user_id, company_name).await?;
    }

    transaction.commit().await?;
    Ok(())
}

async fn seed_demo_company(
    transaction: &mut Transaction<'_, Postgres>,
    organization_id: Uuid,
    user_id: Uuid,
    company_name: &str,
) -> Result<(), sqlx::Error> {
    let company_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO companies (id, organization_id, legal_name, functional_currency_code) \
         VALUES ($1, $2, $3, 'VES')",
    )
    .bind(company_id)
    .bind(organization_id)
    .bind(company_name.trim())
    .execute(&mut **transaction)
    .await?;

    for (currency_code, name) in [("VES", "Bolívar soberano"), ("USD", "Dólar estadounidense")] {
        sqlx::query(
            "INSERT INTO company_currencies (company_id, currency_code, name) VALUES ($1, $2, $3)",
        )
        .bind(company_id)
        .bind(currency_code)
        .bind(name)
        .execute(&mut **transaction)
        .await?;
    }

    let year = chrono::Utc::now().year();
    let year_start = NaiveDate::from_ymd_opt(year, 1, 1).expect("valid calendar year");
    let year_end = NaiveDate::from_ymd_opt(year, 12, 31).expect("valid calendar year");
    let fiscal_year_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO fiscal_years (id, company_id, name, start_date, end_date) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(fiscal_year_id)
    .bind(company_id)
    .bind(year.to_string())
    .bind(year_start)
    .bind(year_end)
    .execute(&mut **transaction)
    .await?;

    let mut current_period_id = Uuid::new_v4();
    for month in 1..=12 {
        let period_start = NaiveDate::from_ymd_opt(year, month, 1).expect("valid month start");
        let next_period_start = if month == 12 {
            NaiveDate::from_ymd_opt(year + 1, 1, 1).expect("valid next year")
        } else {
            NaiveDate::from_ymd_opt(year, month + 1, 1).expect("valid next month")
        };
        let period_end = next_period_start - ChronoDuration::days(1);
        let period_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO accounting_periods (id, company_id, fiscal_year_id, name, start_date, end_date) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(period_id)
        .bind(company_id)
        .bind(fiscal_year_id)
        .bind(format!("{year}-{month:02}"))
        .bind(period_start)
        .bind(period_end)
        .execute(&mut **transaction)
        .await?;
        if month == chrono::Utc::now().month() {
            current_period_id = period_id;
        }
    }

    let accounts = [
        ("1.1.01", "Caja", "asset", "debit"),
        ("1.1.02", "Banco", "asset", "debit"),
        ("1.1.03", "Cuentas por cobrar", "asset", "debit"),
        ("2.1.01", "Cuentas por pagar", "liability", "credit"),
        ("3.1.01", "Capital social", "equity", "credit"),
        ("4.1.01", "Ingresos por servicios", "revenue", "credit"),
        ("5.1.01", "Gastos operativos", "expense", "debit"),
    ];
    let mut cash_account_id = Uuid::nil();
    let mut revenue_account_id = Uuid::nil();
    for (code, name, account_class, normal_balance) in accounts {
        let account_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO chart_accounts (id, company_id, code, name, account_class, normal_balance) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(account_id)
        .bind(company_id)
        .bind(code)
        .bind(name)
        .bind(account_class)
        .bind(normal_balance)
        .execute(&mut **transaction)
        .await?;
        match code {
            "1.1.01" => cash_account_id = account_id,
            "4.1.01" => revenue_account_id = account_id,
            _ => {}
        }
    }

    let journal_entry_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO journal_entries \
         (id, organization_id, company_id, accounting_period_id, entry_date, reference, description, \
          idempotency_key, payload_hash, created_by) \
         VALUES ($1, $2, $3, $4, $5, 'DEMO-001', 'Asiento sintético de demostración', \
                 'demo-seed-entry', $6, $7)",
    )
    .bind(journal_entry_id)
    .bind(organization_id)
    .bind(company_id)
    .bind(current_period_id)
    .bind(chrono::Utc::now().date_naive())
    .bind([0_u8; 32].as_slice())
    .bind(user_id)
    .execute(&mut **transaction)
    .await?;
    for (line_number, account_id, debit, credit, description) in [
        (
            1_i32,
            cash_account_id,
            Decimal::new(250_000, 2),
            Decimal::ZERO,
            "Ingreso en caja",
        ),
        (
            2_i32,
            revenue_account_id,
            Decimal::ZERO,
            Decimal::new(250_000, 2),
            "Ingreso por servicios",
        ),
    ] {
        sqlx::query(
            "INSERT INTO journal_entry_lines \
             (id, company_id, journal_entry_id, account_id, line_number, description, debit, credit) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(company_id)
        .bind(journal_entry_id)
        .bind(account_id)
        .bind(line_number)
        .bind(description)
        .bind(debit)
        .bind(credit)
        .execute(&mut **transaction)
        .await?;
    }
    sqlx::query(
        "UPDATE journal_entries SET status = 'posted', posted_by = $2, posted_at = now() \
         WHERE company_id = $1 AND id = $3",
    )
    .bind(company_id)
    .bind(user_id)
    .bind(journal_entry_id)
    .execute(&mut **transaction)
    .await?;

    Ok(())
}

async fn create_role(
    transaction: &mut Transaction<'_, Postgres>,
    organization_id: Uuid,
    code: &str,
    name: &str,
    is_system: bool,
    permissions: &[&str],
) -> Result<Uuid, sqlx::Error> {
    let role_id = Uuid::new_v4();
    sqlx::query("INSERT INTO roles (id, organization_id, code, name, is_system) VALUES ($1, $2, $3, $4, $5)")
        .bind(role_id)
        .bind(organization_id)
        .bind(code)
        .bind(name)
        .bind(is_system)
        .execute(&mut **transaction)
        .await?;

    for permission in permissions {
        sqlx::query("INSERT INTO role_permissions (organization_id, role_id, permission_code) VALUES ($1, $2, $3)")
            .bind(organization_id)
            .bind(role_id)
            .bind(permission)
            .execute(&mut **transaction)
            .await?;
    }

    Ok(role_id)
}

#[cfg(test)]
mod tests {
    use super::{
        ACCOUNTANT_PERMISSIONS, ASSISTANT_PERMISSIONS, AUDITOR_PERMISSIONS,
        COMPANY_ADMIN_PERMISSIONS, PERMISSIONS,
    };

    #[test]
    fn seeded_roles_include_commercial_permissions() {
        let all_commercial_permissions = [
            "company.commercial_documents.view",
            "company.commercial_documents.manage",
            "company.commercial_documents.approve",
            "company.tax_rules.view",
            "company.tax_rules.manage",
            "company.tax_rules.approve",
        ];
        for permission in all_commercial_permissions {
            assert!(
                PERMISSIONS.iter().any(|(code, _)| *code == permission),
                "permission catalog is missing {permission}"
            );
            assert!(
                COMPANY_ADMIN_PERMISSIONS.contains(&permission),
                "company admin is missing {permission}"
            );
        }

        for permission in [
            "company.commercial_documents.view",
            "company.commercial_documents.manage",
            "company.tax_rules.view",
            "company.tax_rules.manage",
        ] {
            assert!(ACCOUNTANT_PERMISSIONS.contains(&permission));
        }
        for permission in [
            "company.commercial_documents.view",
            "company.tax_rules.view",
        ] {
            assert!(ASSISTANT_PERMISSIONS.contains(&permission));
            assert!(AUDITOR_PERMISSIONS.contains(&permission));
        }
    }
}
