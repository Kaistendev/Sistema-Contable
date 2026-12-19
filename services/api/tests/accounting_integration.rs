#![cfg(feature = "postgres-integration")]

use accounting_api::{ApiState, hash_password, router};
use accounting_infrastructure::PgStore;
use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

struct Fixture {
    app: Router,
    pool: PgPool,
    token: String,
    company_id: Uuid,
    other_company_id: Uuid,
    period_id: Uuid,
    cash_account_id: Uuid,
    revenue_account_id: Uuid,
    other_account_id: Uuid,
}

async fn request(
    app: &Router,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> axum::response::Response {
    let mut builder = Request::builder().method(method).uri(path);
    if body.is_some() {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let body = body
        .map(|value| Body::from(value.to_string()))
        .unwrap_or_else(Body::empty);
    app.clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap()
}

async fn body_json(response: axum::response::Response) -> Value {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn login(app: &Router, email: &str, password: &str) -> String {
    let response = request(
        app,
        Method::POST,
        "/api/v1/auth/sessions",
        None,
        Some(json!({"email": email, "password": password})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    body_json(response).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn fixture() -> Fixture {
    let _ = tracing_subscriber::fmt().with_test_writer().try_init();
    let database_url = std::env::var("TEST_DATABASE_URL")
        .expect("set TEST_DATABASE_URL to an isolated disposable PostgreSQL database");
    let store = PgStore::connect(&database_url).await.unwrap();
    store.migrate().await.unwrap();
    let pool = store.pool().clone();

    let organization_id = Uuid::new_v4();
    let user_id = Uuid::new_v4();
    let company_id = Uuid::new_v4();
    let other_company_id = Uuid::new_v4();
    let role_id = Uuid::new_v4();
    let fiscal_year_id = Uuid::new_v4();
    let period_id = Uuid::new_v4();
    let cash_account_id = Uuid::new_v4();
    let revenue_account_id = Uuid::new_v4();
    let other_account_id = Uuid::new_v4();
    let email = format!("accounting-{}@example.test", Uuid::new_v4());
    let password = "synthetic accounting test password";
    let password_hash = hash_password(password).unwrap();

    sqlx::query("INSERT INTO organizations (id, name) VALUES ($1, $2)")
        .bind(organization_id)
        .bind("Synthetic accounting organization")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO users (id, email, display_name, password_hash) VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(&email)
    .bind("Synthetic accountant")
    .bind(password_hash)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO organization_memberships (organization_id, user_id) VALUES ($1, $2)")
        .bind(organization_id)
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();

    for (id, name) in [
        (company_id, "Synthetic accounting company"),
        (other_company_id, "Synthetic unrelated company"),
    ] {
        sqlx::query("INSERT INTO companies (id, organization_id, legal_name) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(organization_id)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
    }

    for permission in [
        "company.view",
        "company.journal_entries.view",
        "company.journal_entries.manage",
        "company.periods.close",
        "company.audit.view",
    ] {
        sqlx::query("INSERT INTO permissions (code, description) VALUES ($1, $1) ON CONFLICT (code) DO NOTHING")
            .bind(permission)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO roles (id, organization_id, code, name) VALUES ($1, $2, $3, $4)")
        .bind(role_id)
        .bind(organization_id)
        .bind(format!("accounting_{}", Uuid::new_v4()))
        .bind("Synthetic accounting role")
        .execute(&pool)
        .await
        .unwrap();
    for permission in [
        "company.view",
        "company.journal_entries.view",
        "company.journal_entries.manage",
        "company.periods.close",
        "company.audit.view",
    ] {
        sqlx::query("INSERT INTO role_permissions (organization_id, role_id, permission_code) VALUES ($1, $2, $3)")
            .bind(organization_id)
            .bind(role_id)
            .bind(permission)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO company_role_assignments (organization_id, company_id, user_id, role_id, granted_by) VALUES ($1, $2, $3, $4, $3)")
        .bind(organization_id)
        .bind(company_id)
        .bind(user_id)
        .bind(role_id)
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query("INSERT INTO fiscal_years (id, company_id, name, start_date, end_date) VALUES ($1, $2, $3, DATE '2026-01-01', DATE '2026-12-31')")
        .bind(fiscal_year_id)
        .bind(company_id)
        .bind("FY-2026")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO accounting_periods (id, company_id, fiscal_year_id, name, start_date, end_date) VALUES ($1, $2, $3, $4, DATE '2026-01-01', DATE '2026-01-31')")
        .bind(period_id)
        .bind(company_id)
        .bind(fiscal_year_id)
        .bind("January")
        .execute(&pool)
        .await
        .unwrap();

    for (id, company, code, name, class, balance) in [
        (
            cash_account_id,
            company_id,
            "1000",
            "Cash",
            "asset",
            "debit",
        ),
        (
            revenue_account_id,
            company_id,
            "4000",
            "Revenue",
            "revenue",
            "credit",
        ),
        (
            other_account_id,
            other_company_id,
            "1000",
            "Other company cash",
            "asset",
            "debit",
        ),
    ] {
        sqlx::query("INSERT INTO chart_accounts (id, company_id, code, name, account_class, normal_balance) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id)
            .bind(company)
            .bind(code)
            .bind(name)
            .bind(class)
            .bind(balance)
            .execute(&pool)
            .await
            .unwrap();
    }

    let app = router(ApiState::new(pool.clone()));
    let token = login(&app, &email, password).await;
    Fixture {
        app,
        pool,
        token,
        company_id,
        other_company_id,
        period_id,
        cash_account_id,
        revenue_account_id,
        other_account_id,
    }
}

fn entry_body(fixture: &Fixture, idempotency_key: &str) -> Value {
    json!({
        "idempotency_key": idempotency_key,
        "period_id": fixture.period_id,
        "entry_date": "2026-01-15",
        "reference": "MAN-001",
        "description": "Synthetic balanced manual journal",
        "lines": [
            {"account_id": fixture.cash_account_id, "description": "Cash receipt", "debit": "0.30", "credit": "0"},
            {"account_id": fixture.revenue_account_id, "description": "Revenue", "debit": "0", "credit": "0.30"}
        ]
    })
}

#[tokio::test]
async fn phase_two_journal_posting_reversal_and_reports_are_isolated_and_atomic() {
    let fixture = fixture().await;
    let collection_path = format!("/api/v1/companies/{}/journal-entries", fixture.company_id);
    let body = entry_body(&fixture, "manual-2026-001");

    let unbalanced = request(
        &fixture.app,
        Method::POST,
        &collection_path,
        Some(&fixture.token),
        Some(json!({
            "idempotency_key": "unbalanced-001",
            "period_id": fixture.period_id,
            "entry_date": "2026-01-15",
            "description": "Must not persist",
            "lines": [
                {"account_id": fixture.cash_account_id, "debit": "10", "credit": "0"},
                {"account_id": fixture.revenue_account_id, "debit": "0", "credit": "9.99"}
            ]
        })),
    )
    .await;
    assert_eq!(unbalanced.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let cross_company_account = request(
        &fixture.app,
        Method::POST,
        &collection_path,
        Some(&fixture.token),
        Some(json!({
            "idempotency_key": "cross-company-001",
            "period_id": fixture.period_id,
            "entry_date": "2026-01-15",
            "description": "Must reject foreign account",
            "lines": [
                {"account_id": fixture.cash_account_id, "debit": "1", "credit": "0"},
                {"account_id": fixture.other_account_id, "debit": "0", "credit": "1"}
            ]
        })),
    )
    .await;
    let cross_company_status = cross_company_account.status();
    let cross_company_body = body_json(cross_company_account).await;
    assert_eq!(
        cross_company_status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "unexpected response: {cross_company_body}"
    );

    let (first_create, retry_create) = tokio::join!(
        request(
            &fixture.app,
            Method::POST,
            &collection_path,
            Some(&fixture.token),
            Some(body.clone()),
        ),
        request(
            &fixture.app,
            Method::POST,
            &collection_path,
            Some(&fixture.token),
            Some(body),
        ),
    );
    assert!(
        [StatusCode::CREATED, StatusCode::OK].contains(&first_create.status())
            || [StatusCode::CREATED, StatusCode::OK].contains(&retry_create.status())
    );
    let first_status = first_create.status();
    let retry_status = retry_create.status();
    let first = body_json(first_create).await;
    let retry = body_json(retry_create).await;
    assert_eq!(first["id"], retry["id"]);
    assert_eq!(first["total_debit"], "0.3");
    assert_eq!(first["total_credit"], "0.3");
    assert_eq!(first["lines"].as_array().unwrap().len(), 2);
    assert_eq!(first["lines"][0]["line_number"], 1);
    assert_eq!(first["lines"][0]["account_code"], "1000");
    assert!(
        (first_status == StatusCode::CREATED && retry_status == StatusCode::OK)
            || (retry_status == StatusCode::CREATED && first_status == StatusCode::OK)
    );
    let entry_id = first["id"].as_str().unwrap();
    let mut conflicting_payload = entry_body(&fixture, "manual-2026-001");
    conflicting_payload["description"] = json!("A different operation using the same key");
    let key_conflict = request(
        &fixture.app,
        Method::POST,
        &collection_path,
        Some(&fixture.token),
        Some(conflicting_payload),
    )
    .await;
    assert_eq!(key_conflict.status(), StatusCode::CONFLICT);

    let post_path = format!("{collection_path}/{entry_id}/post");
    let posted = request(
        &fixture.app,
        Method::POST,
        &post_path,
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(posted.status(), StatusCode::OK);
    assert_eq!(body_json(posted).await["status"], "posted");
    let post_retry = request(
        &fixture.app,
        Method::POST,
        &post_path,
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(post_retry.status(), StatusCode::OK);

    let reversal_body = json!({
        "idempotency_key": "reversal-2026-001",
        "reversal_date": "2026-01-20",
        "reason": "Synthetic correction"
    });
    let reversal_path = format!("{collection_path}/{entry_id}/reverse");
    let (first_reversal, retry_reversal) = tokio::join!(
        request(
            &fixture.app,
            Method::POST,
            &reversal_path,
            Some(&fixture.token),
            Some(reversal_body.clone()),
        ),
        request(
            &fixture.app,
            Method::POST,
            &reversal_path,
            Some(&fixture.token),
            Some(reversal_body.clone()),
        ),
    );
    let first_reversal_status = first_reversal.status();
    let retry_reversal_status = retry_reversal.status();
    assert!(
        (first_reversal_status == StatusCode::CREATED && retry_reversal_status == StatusCode::OK)
            || (retry_reversal_status == StatusCode::CREATED
                && first_reversal_status == StatusCode::OK)
    );
    let reversal = body_json(first_reversal).await;
    let retry_reversal = body_json(retry_reversal).await;
    assert_eq!(reversal["id"], retry_reversal["id"]);
    assert_eq!(reversal["status"], "posted");
    assert_eq!(reversal["reversal_of"], entry_id);
    let reversal_key_conflict = request(
        &fixture.app,
        Method::POST,
        &reversal_path,
        Some(&fixture.token),
        Some(json!({
            "idempotency_key": "reversal-2026-001",
            "reversal_date": "2026-01-20",
            "reason": "Different correction"
        })),
    )
    .await;
    assert_eq!(reversal_key_conflict.status(), StatusCode::CONFLICT);

    let date_range = "from=2026-01-01&to=2026-01-31";
    let journal = request(
        &fixture.app,
        Method::GET,
        &format!("{collection_path}?{date_range}"),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(journal.status(), StatusCode::OK);
    let journal = body_json(journal).await;
    assert_eq!(journal.as_array().unwrap().len(), 2);
    assert!(
        journal
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| { entry["id"] == entry_id && entry["status"] == "reversed" })
    );

    let ledger = request(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/v1/companies/{}/accounts/{}/ledger?{date_range}",
            fixture.company_id, fixture.cash_account_id
        ),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(ledger.status(), StatusCode::OK);
    let ledger = body_json(ledger).await;
    assert_eq!(ledger.as_array().unwrap().len(), 2);
    assert!(
        ledger
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line["debit"] == "0.3")
    );
    assert!(
        ledger
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line["credit"] == "0.3")
    );

    let trial_balance = request(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/v1/companies/{}/trial-balance?{date_range}",
            fixture.company_id
        ),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(trial_balance.status(), StatusCode::OK);
    let trial_balance = body_json(trial_balance).await;
    assert!(trial_balance.as_array().unwrap().iter().any(|row| {
        row["account_id"] == fixture.cash_account_id.to_string()
            && row["debit_total"] == "0.3"
            && row["credit_total"] == "0.3"
            && row["balance_debit"] == "0"
            && row["balance_credit"] == "0"
    }));

    let foreign_company = request(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/v1/companies/{}/journal-entries?from=2026-01-01&to=2026-01-31",
            fixture.other_company_id
        ),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(foreign_company.status(), StatusCode::NOT_FOUND);

    let pending = request(
        &fixture.app,
        Method::POST,
        &collection_path,
        Some(&fixture.token),
        Some(entry_body(&fixture, "pending-before-close-001")),
    )
    .await;
    assert_eq!(pending.status(), StatusCode::CREATED);
    let pending_id = body_json(pending).await["id"].as_str().unwrap().to_owned();
    let close = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/periods/{}/close",
            fixture.company_id, fixture.period_id
        ),
        Some(&fixture.token),
        Some(json!({"reason": "Synthetic period close"})),
    )
    .await;
    assert_eq!(close.status(), StatusCode::OK);
    let posting_closed_period = request(
        &fixture.app,
        Method::POST,
        &format!("{collection_path}/{pending_id}/post"),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(posting_closed_period.status(), StatusCode::CONFLICT);

    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE company_id = $1 AND entity_type = 'journal_entry'",
    )
    .bind(fixture.company_id)
    .fetch_one(&fixture.pool)
    .await
    .unwrap();
    assert!(audited >= 4);
}
