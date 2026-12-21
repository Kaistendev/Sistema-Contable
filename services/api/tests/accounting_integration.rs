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

async fn body_text(response: axum::response::Response) -> String {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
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
        "company.periods.reopen",
        "company.reports.view",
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
        "company.periods.reopen",
        "company.reports.view",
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

    let reopen = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/periods/{}/reopen",
            fixture.company_id, fixture.period_id
        ),
        Some(&fixture.token),
        Some(json!({"reason": "Synthetic report review requires a correction"})),
    )
    .await;
    assert_eq!(reopen.status(), StatusCode::OK);
    assert_eq!(body_json(reopen).await["status"], "open");
    let reopened_audit: Option<Value> = sqlx::query_scalar(
        "SELECT details FROM audit_events WHERE company_id = $1 AND action = 'accounting_period.reopened' AND entity_id = $2 ORDER BY occurred_at DESC LIMIT 1",
    )
    .bind(fixture.company_id)
    .bind(fixture.period_id.to_string())
    .fetch_optional(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(
        reopened_audit.unwrap()["reason"],
        "Synthetic report review requires a correction"
    );

    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE company_id = $1 AND entity_type = 'journal_entry'",
    )
    .bind(fixture.company_id)
    .fetch_one(&fixture.pool)
    .await
    .unwrap();
    assert!(audited >= 4);
}

#[tokio::test]
async fn financial_statements_are_versioned_traceable_and_exportable() {
    let fixture = fixture().await;
    let collection_path = format!("/api/v1/companies/{}/journal-entries", fixture.company_id);
    let created = request(
        &fixture.app,
        Method::POST,
        &collection_path,
        Some(&fixture.token),
        Some(entry_body(&fixture, &format!("report-{}", Uuid::new_v4()))),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let entry_id = body_json(created).await["id"].as_str().unwrap().to_owned();
    let posted = request(
        &fixture.app,
        Method::POST,
        &format!("{collection_path}/{entry_id}/post"),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(posted.status(), StatusCode::OK);

    let report_path = format!(
        "/api/v1/companies/{}/financial-statements?statement=income_statement&from=2026-01-01&to=2026-01-31",
        fixture.company_id
    );
    let report = request(
        &fixture.app,
        Method::GET,
        &report_path,
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(report.status(), StatusCode::OK);
    let report = body_json(report).await;
    let report_id = report["id"].as_str().unwrap().to_owned();
    assert_eq!(report["report_type"], "income_statement");
    assert_eq!(report["report_version"], "1.0");
    assert_eq!(report["parameters"]["from"], "2026-01-01");
    assert_eq!(report["parameters"]["to"], "2026-01-31");
    assert!(report["generated_at"].as_str().is_some());
    assert!(report["generated_by"].as_str().is_some());
    let revenue = report["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["account_id"] == fixture.revenue_account_id.to_string())
        .unwrap();
    assert_eq!(revenue["net_amount"], "0.3");
    assert!(
        revenue["source_journal_entry_ids"]
            .as_array()
            .unwrap()
            .iter()
            .any(|id| id == &entry_id)
    );

    let retrieved = request(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/v1/companies/{}/financial-reports/{report_id}",
            fixture.company_id
        ),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(retrieved.status(), StatusCode::OK);
    assert_eq!(body_json(retrieved).await, report);

    let balance_sheet = request(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/v1/companies/{}/financial-statements?statement=balance_sheet&from=2026-01-01&to=2026-01-31",
            fixture.company_id
        ),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(balance_sheet.status(), StatusCode::OK);
    let balance_sheet = body_json(balance_sheet).await;
    assert!(
        balance_sheet["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| {
                line["account_id"] == fixture.cash_account_id.to_string()
                    && line["net_amount"] == "0.3"
            })
    );

    let export = request(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/v1/companies/{}/financial-statements/export.csv?statement=income_statement&from=2026-01-01&to=2026-01-31",
            fixture.company_id
        ),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(export.status(), StatusCode::OK);
    assert!(
        export.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/csv")
    );
    let export = body_text(export).await;
    assert!(export.contains("account_code"));
    assert!(export.contains("Revenue"));
    assert!(export.contains(&entry_id));

    let report_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE company_id = $1 AND action = 'financial_report.generated' AND entity_id = $2",
    )
    .bind(fixture.company_id)
    .bind(report_id)
    .fetch_one(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(report_audit, 1);

    let foreign_company = request(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/v1/companies/{}/financial-statements?statement=income_statement&from=2026-01-01&to=2026-01-31",
            fixture.other_company_id
        ),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(foreign_company.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn phase_six_assets_labor_and_costing_are_permissioned_and_reproducible() {
    let fixture = fixture().await;

    for path in [
        format!("/api/v1/companies/{}/assets", fixture.company_id),
        format!("/api/v1/companies/{}/employees", fixture.company_id),
        format!("/api/v1/companies/{}/cost-structures", fixture.company_id),
    ] {
        let response = request(&fixture.app, Method::GET, &path, Some(&fixture.token), None).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }

    let permissions = [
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
    ];
    for permission in permissions {
        sqlx::query(
            "INSERT INTO permissions (code, description) VALUES ($1, $1) ON CONFLICT (code) DO NOTHING",
        )
        .bind(permission)
        .execute(&fixture.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO role_permissions (organization_id, role_id, permission_code) SELECT r.organization_id, r.id, $2 FROM roles r WHERE r.organization_id = (SELECT organization_id FROM companies WHERE id = $1) ON CONFLICT DO NOTHING",
        )
        .bind(fixture.company_id)
        .bind(permission)
        .execute(&fixture.pool)
        .await
        .unwrap();
    }

    sqlx::query(
        "INSERT INTO company_currencies (company_id, currency_code, name, enabled) VALUES ($1, 'VES', 'Synthetic currency', TRUE) ON CONFLICT DO NOTHING",
    )
    .bind(fixture.company_id)
    .execute(&fixture.pool)
    .await
    .unwrap();

    let foreign_company = request(
        &fixture.app,
        Method::GET,
        &format!("/api/v1/companies/{}/assets", fixture.other_company_id),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(foreign_company.status(), StatusCode::NOT_FOUND);

    let asset_methodology = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/business-methodologies",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({
            "module": "assets",
            "code": "synthetic-straight-line",
            "version": "1.0",
            "method": "straight_line_monthly",
            "source": "Synthetic policy approved for integration testing",
            "effective_from": "2026-01-01",
            "parameters": {
                "rounding": "exact_minor_unit_distribution",
                "period_convention": "full_calendar_months"
            }
        })),
    )
    .await;
    assert_eq!(asset_methodology.status(), StatusCode::CREATED);
    let asset_methodology_id = body_json(asset_methodology).await["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let asset = request(
        &fixture.app,
        Method::POST,
        &format!("/api/v1/companies/{}/assets", fixture.company_id),
        Some(&fixture.token),
        Some(json!({
            "code": "SYN-FA-001",
            "name": "Synthetic equipment",
            "acquisition_date": "2026-01-01",
            "available_for_use_date": "2026-01-01",
            "cost": "1200",
            "residual_value": "200",
            "useful_life_months": 10,
            "currency_code": "VES",
            "methodology_id": asset_methodology_id
        })),
    )
    .await;
    assert_eq!(asset.status(), StatusCode::CREATED);
    let asset_id = body_json(asset).await["id"].as_str().unwrap().to_owned();

    let premature_schedule = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/assets/{asset_id}/depreciation-schedule",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({"through": "2026-03-31"})),
    )
    .await;
    assert_eq!(premature_schedule.status(), StatusCode::CONFLICT);

    let approved_methodology = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/business-methodologies/{asset_methodology_id}/approve",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({"module": "assets", "review_reference": "synthetic-review-001"})),
    )
    .await;
    assert_eq!(approved_methodology.status(), StatusCode::OK);

    let movement = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/assets/{asset_id}/movements",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({
            "movement_type": "improvement",
            "effective_date": "2026-02-01",
            "amount": "120",
            "source_reference": "synthetic-improvement-001",
            "description": "Synthetic asset improvement"
        })),
    )
    .await;
    assert_eq!(movement.status(), StatusCode::CREATED);

    let schedule = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/assets/{asset_id}/depreciation-schedule",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({"through": "2026-03-31"})),
    )
    .await;
    assert_eq!(schedule.status(), StatusCode::CREATED);
    let schedule = body_json(schedule).await;
    assert_eq!(schedule["methodology_version"], "1.0");
    assert_eq!(schedule["periods"].as_array().unwrap().len(), 3);
    assert_eq!(schedule["depreciation_total"], "326.66666668");
    let replayed_schedule = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/assets/{asset_id}/depreciation-schedule",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({"through": "2026-03-31"})),
    )
    .await;
    assert_eq!(replayed_schedule.status(), StatusCode::OK);
    assert_eq!(body_json(replayed_schedule).await["id"], schedule["id"]);

    let labor_methodology = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/business-methodologies",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({
            "module": "labor",
            "code": "manual-reviewed-result",
            "version": "1.0",
            "method": "recorded_result",
            "source": "Synthetic reviewed labor policy",
            "effective_from": "2026-01-01",
            "parameters": {"calculation": "externally reviewed"}
        })),
    )
    .await;
    assert_eq!(labor_methodology.status(), StatusCode::CREATED);
    let labor_methodology_id = body_json(labor_methodology).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let labor_approval = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/business-methodologies/{labor_methodology_id}/approve",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({"module": "labor", "review_reference": "synthetic-labor-review-001"})),
    )
    .await;
    assert_eq!(labor_approval.status(), StatusCode::OK);

    let employee = request(
        &fixture.app,
        Method::POST,
        &format!("/api/v1/companies/{}/employees", fixture.company_id),
        Some(&fixture.token),
        Some(json!({
            "employee_code": "SYN-EMP-001",
            "display_name": "Synthetic Employee",
            "job_title": "Analyst",
            "hire_date": "2026-01-01",
            "status": "active"
        })),
    )
    .await;
    assert_eq!(employee.status(), StatusCode::CREATED);
    let employee_id = body_json(employee).await["id"].as_str().unwrap().to_owned();

    let salary = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/employees/{employee_id}/salary-history",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({
            "effective_from": "2026-01-01",
            "base_salary": "1000.25",
            "currency_code": "VES",
            "source_reference": "synthetic-contract-001"
        })),
    )
    .await;
    assert_eq!(salary.status(), StatusCode::CREATED);

    let calculation = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/employees/{employee_id}/labor-calculations",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({
            "calculation_type": "reviewed_estimate",
            "methodology_id": labor_methodology_id,
            "period_start": "2026-01-01",
            "period_end": "2026-01-31",
            "inputs": {"base_salary": "1000.25", "review_reference": "synthetic-case-001"},
            "result_amount": "125.50",
            "currency_code": "VES"
        })),
    )
    .await;
    assert_eq!(calculation.status(), StatusCode::CREATED);
    let calculation = body_json(calculation).await;
    assert_eq!(calculation["result_amount"], "125.5");
    assert_eq!(calculation["methodology_version"], "1.0");
    assert_eq!(calculation["inputs"]["base_salary"], "1000.25");

    let cost_methodology = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/business-methodologies",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({
            "module": "costing",
            "code": "component-sum",
            "version": "1.0",
            "method": "component_sum",
            "source": "Synthetic explicit cost policy",
            "effective_from": "2026-01-01",
            "parameters": {"allocation_basis": "explicit component quantities"}
        })),
    )
    .await;
    assert_eq!(cost_methodology.status(), StatusCode::CREATED);
    let cost_methodology_id = body_json(cost_methodology).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let cost_approval = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/business-methodologies/{cost_methodology_id}/approve",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({"module": "costing", "review_reference": "synthetic-cost-review-001"})),
    )
    .await;
    assert_eq!(cost_approval.status(), StatusCode::OK);

    let cost_structure = request(
        &fixture.app,
        Method::POST,
        &format!("/api/v1/companies/{}/cost-structures", fixture.company_id),
        Some(&fixture.token),
        Some(json!({
            "code": "SYN-SERVICE-001",
            "version": "1.0",
            "name": "Synthetic service",
            "output_unit": "job",
            "methodology_id": cost_methodology_id,
            "currency_code": "VES",
            "components": [
                {"code": "labor", "description": "Direct labor", "component_type": "direct_labor", "quantity": "2", "unit_amount": "50", "allocation_basis": "1"},
                {"code": "overhead", "description": "Explicit overhead", "component_type": "overhead", "quantity": "3", "unit_amount": "20", "allocation_basis": "1"}
            ]
        })),
    )
    .await;
    assert_eq!(cost_structure.status(), StatusCode::CREATED);
    let cost_structure_id = body_json(cost_structure).await["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let cost_run = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/cost-structures/{cost_structure_id}/runs",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({"output_quantity": "2", "effective_date": "2026-03-31"})),
    )
    .await;
    assert_eq!(cost_run.status(), StatusCode::CREATED);
    let cost_run = body_json(cost_run).await;
    assert_eq!(cost_run["total_cost"], "160");
    assert_eq!(cost_run["unit_cost"], "80");
    assert_eq!(cost_run["components"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn phase_seven_adjustment_runs_are_versioned_separate_and_do_not_change_the_ledger() {
    let fixture = fixture().await;
    for permission in [
        "company.adjustments.view",
        "company.adjustments.manage",
        "company.adjustments.approve",
        "company.adjustments.calculate",
    ] {
        sqlx::query(
            "INSERT INTO permissions (code, description) VALUES ($1, $1) ON CONFLICT (code) DO NOTHING",
        )
        .bind(permission)
        .execute(&fixture.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO role_permissions (organization_id, role_id, permission_code) SELECT r.organization_id, r.id, $2 FROM roles r WHERE r.organization_id = (SELECT organization_id FROM companies WHERE id = $1) ON CONFLICT DO NOTHING",
        )
        .bind(fixture.company_id)
        .bind(permission)
        .execute(&fixture.pool)
        .await
        .unwrap();
    }

    let entry = request(
        &fixture.app,
        Method::POST,
        &format!("/api/v1/companies/{}/journal-entries", fixture.company_id),
        Some(&fixture.token),
        Some(entry_body(&fixture, "adjustment-source-entry-001")),
    )
    .await;
    assert_eq!(entry.status(), StatusCode::CREATED);
    let entry_id = body_json(entry).await["id"].as_str().unwrap().to_owned();
    let posted = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/journal-entries/{entry_id}/post",
            fixture.company_id
        ),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(posted.status(), StatusCode::OK);
    let close_period = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/periods/{}/close",
            fixture.company_id, fixture.period_id
        ),
        Some(&fixture.token),
        Some(json!({"reason": "Synthetic adjustment workpaper source is finalized"})),
    )
    .await;
    assert_eq!(close_period.status(), StatusCode::OK);
    let source_line_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM journal_entry_lines WHERE company_id = $1 AND journal_entry_id = $2 AND line_number = 1",
    )
    .bind(fixture.company_id)
    .bind(Uuid::parse_str(&entry_id).unwrap())
    .fetch_one(&fixture.pool)
    .await
    .unwrap();

    let create_methodology = |adjustment_type: &'static str, code: &'static str| {
        json!({
            "adjustment_type": adjustment_type,
            "code": code,
            "version": "1.0",
            "method": "indexed_amount",
            "source": "Synthetic methodology reviewed for integration testing",
            "effective_from": "2026-01-01",
            "effective_to": null,
            "parameters": {
                "rounding": "exact_eight_decimal_places",
                "index_code": "SYNTHETIC-CPI"
            }
        })
    };
    let approve_methodology = |adjustment_type: &'static str| {
        json!({
            "adjustment_type": adjustment_type,
            "review_reference": format!("synthetic-review-{adjustment_type}")
        })
    };
    let methodology_path = format!(
        "/api/v1/companies/{}/adjustment-methodologies",
        fixture.company_id
    );
    let fiscal_methodology = request(
        &fixture.app,
        Method::POST,
        &methodology_path,
        Some(&fixture.token),
        Some(create_methodology("fiscal_adjustment", "synthetic-fiscal")),
    )
    .await;
    assert_eq!(fiscal_methodology.status(), StatusCode::CREATED);
    let fiscal_methodology_id = body_json(fiscal_methodology).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let unapproved_run = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/fiscal-adjustment-runs",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({
            "period_id": fixture.period_id,
            "methodology_id": fiscal_methodology_id,
            "idempotency_key": "fiscal-adjustment-001",
            "workpapers": [{
                "journal_entry_line_id": source_line_id,
                "base_amount": "0.3",
                "base_index_date": "2026-01-01",
                "target_index_date": "2026-01-31",
                "source_reference": "Synthetic source line"
            }]
        })),
    )
    .await;
    assert_eq!(unapproved_run.status(), StatusCode::CONFLICT);

    let fiscal_methodology_approval = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/adjustment-methodologies/{fiscal_methodology_id}/approve",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(approve_methodology("fiscal_adjustment")),
    )
    .await;
    assert_eq!(fiscal_methodology_approval.status(), StatusCode::OK);

    let mut index_ids = Vec::new();
    for (date, value) in [("2026-01-01", "100"), ("2026-01-31", "130")] {
        let index = request(
            &fixture.app,
            Method::POST,
            &format!(
                "/api/v1/companies/{}/adjustment-indices",
                fixture.company_id
            ),
            Some(&fixture.token),
            Some(json!({
                "index_code": "SYNTHETIC-CPI",
                "index_date": date,
                "index_value": value,
                "source_reference": "Synthetic published index",
                "source_description": "Fictional data for integration testing"
            })),
        )
        .await;
        assert_eq!(index.status(), StatusCode::CREATED);
        index_ids.push(body_json(index).await["id"].as_str().unwrap().to_owned());
    }
    let unapproved_index_run = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/fiscal-adjustment-runs",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({
            "period_id": fixture.period_id,
            "methodology_id": fiscal_methodology_id,
            "idempotency_key": "fiscal-adjustment-unapproved-index",
            "workpapers": [{
                "journal_entry_line_id": source_line_id,
                "base_amount": "0.3",
                "base_index_date": "2026-01-01",
                "target_index_date": "2026-01-31",
                "source_reference": "Synthetic source line"
            }]
        })),
    )
    .await;
    assert_eq!(unapproved_index_run.status(), StatusCode::CONFLICT);

    for index_id in &index_ids {
        let approval = request(
            &fixture.app,
            Method::POST,
            &format!(
                "/api/v1/companies/{}/adjustment-indices/{index_id}/approve",
                fixture.company_id
            ),
            Some(&fixture.token),
            Some(json!({"review_reference": "synthetic-index-review-001"})),
        )
        .await;
        assert_eq!(approval.status(), StatusCode::OK);
    }

    let fiscal_run_path = format!(
        "/api/v1/companies/{}/fiscal-adjustment-runs",
        fixture.company_id
    );
    let fiscal_run_body = json!({
        "period_id": fixture.period_id,
        "methodology_id": fiscal_methodology_id,
        "idempotency_key": "fiscal-adjustment-001",
        "workpapers": [{
            "journal_entry_line_id": source_line_id,
            "base_amount": "0.3",
            "base_index_date": "2026-01-01",
            "target_index_date": "2026-01-31",
            "source_reference": "Synthetic source line"
        }]
    });
    let fiscal_run = request(
        &fixture.app,
        Method::POST,
        &fiscal_run_path,
        Some(&fixture.token),
        Some(fiscal_run_body.clone()),
    )
    .await;
    assert_eq!(fiscal_run.status(), StatusCode::CREATED);
    let fiscal_run = body_json(fiscal_run).await;
    assert_eq!(fiscal_run["adjustment_type"], "fiscal_adjustment");
    assert_eq!(
        fiscal_run["methodology_source"],
        "Synthetic methodology reviewed for integration testing"
    );
    assert_eq!(
        fiscal_run["methodology_review_reference"],
        "synthetic-review-fiscal_adjustment"
    );
    assert_eq!(fiscal_run["workpapers"][0]["adjustment_amount"], "0.09");
    assert_eq!(
        fiscal_run["workpapers"][0]["base_index_source_reference"],
        "Synthetic published index"
    );
    assert_eq!(
        fiscal_run["workpapers"][0]["target_index_review_reference"],
        "synthetic-index-review-001"
    );
    assert_eq!(
        fiscal_run["workpapers"][0]["journal_entry_line_id"],
        source_line_id.to_string()
    );
    let fiscal_retry = request(
        &fixture.app,
        Method::POST,
        &fiscal_run_path,
        Some(&fixture.token),
        Some(fiscal_run_body.clone()),
    )
    .await;
    assert_eq!(fiscal_retry.status(), StatusCode::OK);
    assert_eq!(body_json(fiscal_retry).await["id"], fiscal_run["id"]);
    let mut conflicting_payload = fiscal_run_body;
    conflicting_payload["workpapers"][0]["source_reference"] =
        json!("A different source using the same key");
    let idempotency_conflict = request(
        &fixture.app,
        Method::POST,
        &fiscal_run_path,
        Some(&fixture.token),
        Some(conflicting_payload),
    )
    .await;
    assert_eq!(idempotency_conflict.status(), StatusCode::CONFLICT);
    let fiscal_run_id = fiscal_run["id"].as_str().unwrap().to_owned();
    let fiscal_review = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/fiscal-adjustment-runs/{fiscal_run_id}/review",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({"review_reference": "synthetic-professional-review-001"})),
    )
    .await;
    assert_eq!(fiscal_review.status(), StatusCode::OK);
    assert_eq!(body_json(fiscal_review).await["status"], "reviewed");
    let protected_index = sqlx::query(
        "UPDATE adjustment_indices SET source_description = 'tampered' WHERE company_id = $1 AND id = $2",
    )
    .bind(fixture.company_id)
    .bind(Uuid::parse_str(&index_ids[0]).unwrap())
    .execute(&fixture.pool)
    .await;
    assert!(protected_index.is_err());
    let protected_methodology = sqlx::query(
        "UPDATE adjustment_methodologies SET source = 'tampered' WHERE company_id = $1 AND id = $2",
    )
    .bind(fixture.company_id)
    .bind(Uuid::parse_str(&fiscal_methodology_id).unwrap())
    .execute(&fixture.pool)
    .await;
    assert!(protected_methodology.is_err());
    let protected_workpaper = sqlx::query(
        "UPDATE adjustment_workpapers SET source_reference = 'tampered' WHERE company_id = $1 AND adjustment_run_id = $2",
    )
    .bind(fixture.company_id)
    .bind(Uuid::parse_str(&fiscal_run_id).unwrap())
    .execute(&fixture.pool)
    .await;
    assert!(protected_workpaper.is_err());

    let reexpression_methodology = request(
        &fixture.app,
        Method::POST,
        &methodology_path,
        Some(&fixture.token),
        Some(create_methodology(
            "financial_reexpression",
            "synthetic-reexpression",
        )),
    )
    .await;
    assert_eq!(reexpression_methodology.status(), StatusCode::CREATED);
    let reexpression_methodology_id = body_json(reexpression_methodology).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let reexpression_approval = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/adjustment-methodologies/{reexpression_methodology_id}/approve",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(approve_methodology("financial_reexpression")),
    )
    .await;
    assert_eq!(reexpression_approval.status(), StatusCode::OK);
    let reexpression_run = request(
        &fixture.app,
        Method::POST,
        &format!(
            "/api/v1/companies/{}/financial-reexpression-runs",
            fixture.company_id
        ),
        Some(&fixture.token),
        Some(json!({
            "period_id": fixture.period_id,
            "methodology_id": reexpression_methodology_id,
            "idempotency_key": "financial-reexpression-001",
            "workpapers": [{
                "journal_entry_line_id": source_line_id,
                "base_amount": "0.3",
                "base_index_date": "2026-01-01",
                "target_index_date": "2026-01-31",
                "source_reference": "Synthetic source line"
            }]
        })),
    )
    .await;
    assert_eq!(reexpression_run.status(), StatusCode::CREATED);
    let reexpression_run = body_json(reexpression_run).await;
    assert_eq!(
        reexpression_run["adjustment_type"],
        "financial_reexpression"
    );
    assert_eq!(
        reexpression_run["workpapers"][0]["adjustment_amount"],
        "0.09"
    );
    assert_ne!(reexpression_run["id"], fiscal_run["id"]);

    let foreign_company = request(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/v1/companies/{}/fiscal-adjustment-runs/{}",
            fixture.other_company_id, fiscal_run_id
        ),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(foreign_company.status(), StatusCode::NOT_FOUND);

    let ledger_total: rust_decimal::Decimal = sqlx::query_scalar(
        "SELECT debit FROM journal_entry_lines WHERE company_id = $1 AND id = $2",
    )
    .bind(fixture.company_id)
    .bind(source_line_id)
    .fetch_one(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(ledger_total, rust_decimal::Decimal::new(30, 2));
}
