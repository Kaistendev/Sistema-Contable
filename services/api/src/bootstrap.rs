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
    "company.journal_entries.view",
    "company.journal_entries.manage",
    "company.audit.view",
];

const ACCOUNTANT_PERMISSIONS: &[&str] = &[
    "company.view",
    "company.accounts.view",
    "company.accounts.manage",
    "company.journal_entries.view",
    "company.journal_entries.manage",
    "company.periods.manage",
];

const ASSISTANT_PERMISSIONS: &[&str] = &[
    "company.view",
    "company.accounts.view",
    "company.journal_entries.view",
];
const AUDITOR_PERMISSIONS: &[&str] = &[
    "company.view",
    "company.accounts.view",
    "company.journal_entries.view",
    "company.audit.view",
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
    let organization_name = organization_name.trim();
    let display_name = display_name.trim();
    let email = email.trim().to_ascii_lowercase();
    if organization_name.is_empty()
        || display_name.is_empty()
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
        "INSERT INTO users (id, email, display_name, password_hash) VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(email)
    .bind(display_name)
    .bind(password_hash)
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

    transaction.commit().await?;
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
