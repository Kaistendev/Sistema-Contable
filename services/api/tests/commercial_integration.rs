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
    expense_account_id: Uuid,
    payable_account_id: Uuid,
    receivable_account_id: Uuid,
    revenue_account_id: Uuid,
    tax_payable_account_id: Uuid,
    tax_recoverable_account_id: Uuid,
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
    let expense_account_id = Uuid::new_v4();
    let payable_account_id = Uuid::new_v4();
    let receivable_account_id = Uuid::new_v4();
    let revenue_account_id = Uuid::new_v4();
    let tax_payable_account_id = Uuid::new_v4();
    let tax_recoverable_account_id = Uuid::new_v4();
    let email = format!("commercial-{}@example.test", Uuid::new_v4());
    let password = "synthetic commercial test password";

    sqlx::query("INSERT INTO organizations (id, name) VALUES ($1, $2)")
        .bind(organization_id)
        .bind("Synthetic commercial organization")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO users (id, email, display_name, password_hash) VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(&email)
    .bind("Synthetic commercial accountant")
    .bind(hash_password(password).unwrap())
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
        (company_id, "Synthetic commercial company"),
        (other_company_id, "Synthetic other company"),
    ] {
        sqlx::query("INSERT INTO companies (id, organization_id, legal_name) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(organization_id)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
    }

    sqlx::query(
        "INSERT INTO company_currencies (company_id, currency_code, name, enabled) VALUES ($1, 'VES', 'Synthetic bolívar', TRUE)",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO company_currencies (company_id, currency_code, name, enabled) VALUES ($1, 'USD', 'Synthetic dollar', TRUE)",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE companies SET functional_currency_code = 'VES' WHERE id = $1")
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();

    let permissions = [
        "company.view",
        "company.journal_entries.view",
        "company.journal_entries.manage",
        "company.commercial_documents.view",
        "company.commercial_documents.manage",
        "company.commercial_documents.approve",
        "company.tax_rules.view",
        "company.tax_rules.manage",
        "company.tax_rules.approve",
        "company.treasury.view",
        "company.treasury.manage",
        "company.reports.view",
    ];
    for permission in permissions {
        sqlx::query(
            "INSERT INTO permissions (code, description) VALUES ($1, $1) ON CONFLICT (code) DO NOTHING",
        )
        .bind(permission)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query("INSERT INTO roles (id, organization_id, code, name) VALUES ($1, $2, $3, $4)")
        .bind(role_id)
        .bind(organization_id)
        .bind(format!("commercial_{}", Uuid::new_v4()))
        .bind("Synthetic commercial accountant")
        .execute(&pool)
        .await
        .unwrap();
    for permission in permissions {
        sqlx::query(
            "INSERT INTO role_permissions (organization_id, role_id, permission_code) VALUES ($1, $2, $3)",
        )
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

    for (id, code, name, account_class, normal_balance) in [
        (expense_account_id, "6000", "Expense", "expense", "debit"),
        (
            payable_account_id,
            "2000",
            "Accounts payable",
            "liability",
            "credit",
        ),
        (
            receivable_account_id,
            "1100",
            "Accounts receivable",
            "asset",
            "debit",
        ),
        (revenue_account_id, "4000", "Revenue", "revenue", "credit"),
        (
            tax_payable_account_id,
            "2100",
            "Tax payable",
            "liability",
            "credit",
        ),
        (
            tax_recoverable_account_id,
            "1200",
            "Recoverable tax",
            "asset",
            "debit",
        ),
    ] {
        sqlx::query("INSERT INTO chart_accounts (id, company_id, code, name, account_class, normal_balance) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id)
            .bind(company_id)
            .bind(code)
            .bind(name)
            .bind(account_class)
            .bind(normal_balance)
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
        expense_account_id,
        payable_account_id,
        receivable_account_id,
        revenue_account_id,
        tax_payable_account_id,
        tax_recoverable_account_id,
    }
}

fn tax_rule_body(fixture: &Fixture, code: &str, source: Option<&str>) -> Value {
    tax_rule_revision_body(fixture, code, "0.16", "synthetic-v1", "purchase", source)
}

fn tax_rule_revision_body(
    fixture: &Fixture,
    code: &str,
    rate: &str,
    version: &str,
    operation: &str,
    source: Option<&str>,
) -> Value {
    json!({
        "code": code,
        "name": "Synthetic configurable tax",
        "rule_type": "tax",
        "operation_type": operation,
        "rate": rate,
        "effective_from": "2026-01-01",
        "effective_to": null,
        "source_reference": source,
        "source_version": version,
        "approval_note": "Synthetic test rule; not a legal rate",
        "liability_account_id": fixture.tax_payable_account_id,
        "recoverable_account_id": fixture.tax_recoverable_account_id
    })
}

fn purchase_invoice_body(fixture: &Fixture, third_party_id: Uuid, rule_id: Uuid) -> Value {
    json!({
        "idempotency_key": format!("purchase-{}", Uuid::new_v4()),
        "document_type": "purchase_invoice",
        "document_number": format!("SYN-{}", Uuid::new_v4()),
        "third_party_id": third_party_id,
        "control_account_id": fixture.payable_account_id,
        "related_document_id": null,
        "period_id": fixture.period_id,
        "issued_on": "2026-01-10",
        "received_on": "2026-01-11",
        "due_on": "2026-01-31",
        "accounting_date": "2026-01-11",
        "currency_code": "VES",
        "exchange_rate": "1",
        "description": "Synthetic consulting service",
        "lines": [{
            "description": "Consulting service",
            "quantity": "2",
            "unit_price": "100",
            "discount": "0",
            "account_id": fixture.expense_account_id,
            "tax_rule_id": rule_id
        }]
    })
}

fn sales_invoice_body(fixture: &Fixture, third_party_id: Uuid, rule_id: Uuid) -> Value {
    json!({
        "idempotency_key": format!("sales-{}", Uuid::new_v4()),
        "document_type": "sales_invoice",
        "document_number": format!("SYN-SALES-{}", Uuid::new_v4()),
        "third_party_id": third_party_id,
        "control_account_id": fixture.receivable_account_id,
        "related_document_id": null,
        "period_id": fixture.period_id,
        "issued_on": "2026-01-12",
        "received_on": null,
        "due_on": "2026-01-31",
        "accounting_date": "2026-01-12",
        "currency_code": "USD",
        "exchange_rate": "2.5",
        "description": "Synthetic consulting sale",
        "lines": [{
            "description": "Consulting service",
            "quantity": "2",
            "unit_price": "100",
            "discount": "0",
            "account_id": fixture.revenue_account_id,
            "tax_rule_id": rule_id
        }]
    })
}

async fn create_posted_local_sales_invoice(fixture: &Fixture, third_party_id: Uuid) -> Uuid {
    let tax_path = format!("/api/v1/companies/{}/tax-rules", fixture.company_id);
    let created_rule = request(
        &fixture.app,
        Method::POST,
        &tax_path,
        Some(&fixture.token),
        Some(tax_rule_revision_body(
            fixture,
            &format!("TREASURY_TAX_{}", Uuid::new_v4()),
            "0",
            "synthetic-treasury-v1",
            "sale",
            Some("Synthetic treasury integration test"),
        )),
    )
    .await;
    assert_eq!(created_rule.status(), StatusCode::CREATED);
    let rule_id = Uuid::parse_str(body_json(created_rule).await["id"].as_str().unwrap()).unwrap();
    let approved_rule = request(
        &fixture.app,
        Method::POST,
        &format!("{tax_path}/{rule_id}/approve"),
        Some(&fixture.token),
        Some(json!({"approval_note": "Synthetic treasury test rule approved"})),
    )
    .await;
    assert_eq!(approved_rule.status(), StatusCode::OK);

    let documents_path = format!(
        "/api/v1/companies/{}/commercial-documents",
        fixture.company_id
    );
    let mut body = sales_invoice_body(fixture, third_party_id, rule_id);
    body["currency_code"] = json!("VES");
    body["exchange_rate"] = json!("1");
    let created = request(
        &fixture.app,
        Method::POST,
        &documents_path,
        Some(&fixture.token),
        Some(body),
    )
    .await;
    let status = created.status();
    let created = body_json(created).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "unexpected response: {created}"
    );
    let document_id = created["id"].as_str().unwrap().to_owned();

    for action in ["submit", "approve"] {
        let response = request(
            &fixture.app,
            Method::POST,
            &format!("{documents_path}/{document_id}/{action}"),
            Some(&fixture.token),
            Some(json!({})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
    }
    let posted = request(
        &fixture.app,
        Method::POST,
        &format!("{documents_path}/{document_id}/post"),
        Some(&fixture.token),
        Some(json!({"idempotency_key": format!("treasury-invoice-{}", Uuid::new_v4())})),
    )
    .await;
    assert_eq!(posted.status(), StatusCode::OK);
    Uuid::parse_str(&document_id).unwrap()
}

async fn create_treasury_account(fixture: &Fixture, name: &str, account_code: &str) -> Uuid {
    let chart_account_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO chart_accounts (id, company_id, code, name, account_class, normal_balance) \
         VALUES ($1, $2, $3, $4, 'asset', 'debit')",
    )
    .bind(chart_account_id)
    .bind(fixture.company_id)
    .bind(account_code)
    .bind(name)
    .execute(&fixture.pool)
    .await
    .unwrap();

    let path = format!("/api/v1/companies/{}/treasury-accounts", fixture.company_id);
    let response = request(
        &fixture.app,
        Method::POST,
        &path,
        Some(&fixture.token),
        Some(json!({
            "name": name,
            "account_type": "bank",
            "currency_code": "VES",
            "chart_account_id": chart_account_id,
            "bank_name": "Synthetic Bank"
        })),
    )
    .await;
    let status = response.status();
    let body = body_json(response).await;
    assert_eq!(status, StatusCode::CREATED, "unexpected response: {body}");
    Uuid::parse_str(body["id"].as_str().unwrap()).unwrap()
}

async fn create_third_party(fixture: &Fixture, roles: Value) -> Uuid {
    let path = format!("/api/v1/companies/{}/third-parties", fixture.company_id);
    let response = request(
        &fixture.app,
        Method::POST,
        &path,
        Some(&fixture.token),
        Some(json!({
            "identification_type": "rif",
            "identification_number": format!("J-{}", Uuid::new_v4().simple()),
            "display_name": "Synthetic supplier and customer",
            "email": "synthetic@example.test",
            "phone": null,
            "address": "Synthetic address",
            "payment_terms_days": 30,
            "roles": roles
        })),
    )
    .await;
    let status = response.status();
    assert_eq!(status, StatusCode::CREATED, "unexpected status: {status}");
    let body = body_json(response).await;
    Uuid::parse_str(body["id"].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn third_parties_support_multiple_roles_and_are_isolated_by_company() {
    let fixture = fixture().await;
    let id = create_third_party(&fixture, json!(["supplier", "customer"])).await;
    let company_path = format!("/api/v1/companies/{}/third-parties", fixture.company_id);
    let listed = request(
        &fixture.app,
        Method::GET,
        &company_path,
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(listed.status(), StatusCode::OK);
    let listed = body_json(listed).await;
    assert!(
        listed
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"] == id.to_string())
    );

    let other_company_path = format!(
        "/api/v1/companies/{}/third-parties",
        fixture.other_company_id
    );
    let cross_company = request(
        &fixture.app,
        Method::GET,
        &other_company_path,
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(cross_company.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn tax_rules_require_sources_and_pending_rules_cannot_calculate_documents() {
    let fixture = fixture().await;
    let tax_path = format!("/api/v1/companies/{}/tax-rules", fixture.company_id);
    let missing_source = request(
        &fixture.app,
        Method::POST,
        &tax_path,
        Some(&fixture.token),
        Some(tax_rule_body(&fixture, "NO_SOURCE", None)),
    )
    .await;
    assert_eq!(missing_source.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let created = request(
        &fixture.app,
        Method::POST,
        &tax_path,
        Some(&fixture.token),
        Some(tax_rule_body(
            &fixture,
            "SYNTHETIC_TAX",
            Some("Synthetic test reference"),
        )),
    )
    .await;
    let status = created.status();
    assert_eq!(status, StatusCode::CREATED, "unexpected status: {status}");
    let body = body_json(created).await;
    assert_eq!(body["status"], "pending_approval");
    let rule_id = Uuid::parse_str(body["id"].as_str().unwrap()).unwrap();

    let third_party_id = create_third_party(&fixture, json!(["supplier"])).await;
    let document_path = format!(
        "/api/v1/companies/{}/commercial-documents",
        fixture.company_id
    );
    let document = request(
        &fixture.app,
        Method::POST,
        &document_path,
        Some(&fixture.token),
        Some(purchase_invoice_body(&fixture, third_party_id, rule_id)),
    )
    .await;
    assert_eq!(document.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn posting_a_purchase_invoice_atomically_creates_its_payable_and_journal_and_books_reconcile()
{
    let fixture = fixture().await;
    let third_party_id = create_third_party(&fixture, json!(["supplier"])).await;
    let tax_path = format!("/api/v1/companies/{}/tax-rules", fixture.company_id);
    let created_rule = request(
        &fixture.app,
        Method::POST,
        &tax_path,
        Some(&fixture.token),
        Some(tax_rule_body(
            &fixture,
            "SYNTHETIC_TAX",
            Some("Synthetic approved test reference"),
        )),
    )
    .await;
    assert_eq!(created_rule.status(), StatusCode::CREATED);
    let created_rule = body_json(created_rule).await;
    let rule_id = Uuid::parse_str(created_rule["id"].as_str().unwrap()).unwrap();
    let approval_path = format!("{tax_path}/{rule_id}/approve");
    let approved_rule = request(
        &fixture.app,
        Method::POST,
        &approval_path,
        Some(&fixture.token),
        Some(json!({"approval_note": "Approved for synthetic integration test"})),
    )
    .await;
    assert_eq!(approved_rule.status(), StatusCode::OK);

    let documents_path = format!(
        "/api/v1/companies/{}/commercial-documents",
        fixture.company_id
    );
    let body = purchase_invoice_body(&fixture, third_party_id, rule_id);
    let created = request(
        &fixture.app,
        Method::POST,
        &documents_path,
        Some(&fixture.token),
        Some(body.clone()),
    )
    .await;
    let created_status = created.status();
    let created_body = body_json(created).await;
    assert_eq!(
        created_status,
        StatusCode::CREATED,
        "unexpected response: {created_body}"
    );
    assert_eq!(created_body["status"], "draft");
    assert_eq!(created_body["subtotal"], "200.00000000");
    assert_eq!(created_body["tax_total"], "32.00000000");
    assert_eq!(created_body["total"], "232.00000000");
    assert_eq!(created_body["tax_details"][0]["version"], 1);
    let document_id = Uuid::parse_str(created_body["id"].as_str().unwrap()).unwrap();

    let duplicate = request(
        &fixture.app,
        Method::POST,
        &documents_path,
        Some(&fixture.token),
        Some(body.clone()),
    )
    .await;
    assert_eq!(duplicate.status(), StatusCode::OK);
    let duplicate = body_json(duplicate).await;
    assert_eq!(duplicate["id"], document_id.to_string());

    let mut conflicting_retry = body.clone();
    conflicting_retry["document_number"] = json!("SYN-CONFLICTING-RETRY");
    let conflicting_retry = request(
        &fixture.app,
        Method::POST,
        &documents_path,
        Some(&fixture.token),
        Some(conflicting_retry),
    )
    .await;
    assert_eq!(conflicting_retry.status(), StatusCode::CONFLICT);

    let submit_path = format!("{documents_path}/{document_id}/submit");
    assert_eq!(
        request(
            &fixture.app,
            Method::POST,
            &submit_path,
            Some(&fixture.token),
            Some(json!({}))
        )
        .await
        .status(),
        StatusCode::OK
    );
    let approve_path = format!("{documents_path}/{document_id}/approve");
    assert_eq!(
        request(
            &fixture.app,
            Method::POST,
            &approve_path,
            Some(&fixture.token),
            Some(json!({}))
        )
        .await
        .status(),
        StatusCode::OK
    );
    let post_path = format!("{documents_path}/{document_id}/post");
    let posting_key = format!("post-{}", Uuid::new_v4());
    let post_body = json!({"idempotency_key": posting_key});
    let posted = request(
        &fixture.app,
        Method::POST,
        &post_path,
        Some(&fixture.token),
        Some(post_body.clone()),
    )
    .await;
    let posted_status = posted.status();
    let posted = body_json(posted).await;
    assert_eq!(
        posted_status,
        StatusCode::OK,
        "unexpected response: {posted}"
    );
    assert_eq!(posted["status"], "posted");
    let journal_entry_id = posted["journal_entry_id"].as_str().unwrap();
    let posted_retry = request(
        &fixture.app,
        Method::POST,
        &post_path,
        Some(&fixture.token),
        Some(post_body),
    )
    .await;
    assert_eq!(posted_retry.status(), StatusCode::OK);
    assert_eq!(
        body_json(posted_retry).await["journal_entry_id"],
        journal_entry_id
    );

    let journal_path = format!(
        "/api/v1/companies/{}/journal-entries/{journal_entry_id}",
        fixture.company_id
    );
    let journal = request(
        &fixture.app,
        Method::GET,
        &journal_path,
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(journal.status(), StatusCode::OK);
    let journal = body_json(journal).await;
    assert_eq!(journal["total_debit"], "232");
    assert_eq!(journal["total_credit"], "232");
    assert_eq!(journal["source_document_id"], document_id.to_string());

    let purchase_book_path = format!(
        "/api/v1/companies/{}/purchase-book?from=2026-01-01&to=2026-01-31",
        fixture.company_id
    );
    let purchase_book = request(
        &fixture.app,
        Method::GET,
        &purchase_book_path,
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(purchase_book.status(), StatusCode::OK);
    let purchase_book = body_json(purchase_book).await;
    assert_eq!(purchase_book.as_array().unwrap().len(), 1);
    assert_eq!(purchase_book[0]["document_id"], document_id.to_string());
    assert_eq!(purchase_book[0]["tax_total"], "32.00000000");

    let invoice_payable: Option<(String, String)> = sqlx::query_as(
        "SELECT status, balance::text FROM commercial_document_balances WHERE company_id = $1 AND document_id = $2",
    )
    .bind(fixture.company_id)
    .bind(document_id)
    .fetch_optional(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(
        invoice_payable,
        Some(("open".to_owned(), "232.00000000".to_owned()))
    );
    assert_ne!(fixture.payable_account_id, fixture.expense_account_id);
    assert_ne!(
        fixture.tax_payable_account_id,
        fixture.receivable_account_id
    );
    assert_ne!(fixture.revenue_account_id, fixture.expense_account_id);

    let revised_rule = request(
        &fixture.app,
        Method::POST,
        &tax_path,
        Some(&fixture.token),
        Some(tax_rule_revision_body(
            &fixture,
            "SYNTHETIC_TAX",
            "0.05",
            "synthetic-v2",
            "purchase",
            Some("Synthetic revised test reference"),
        )),
    )
    .await;
    assert_eq!(revised_rule.status(), StatusCode::CREATED);
    assert_eq!(body_json(revised_rule).await["version"], 2);
    let invoice_path = format!("{documents_path}/{document_id}");
    let historical_invoice = request(
        &fixture.app,
        Method::GET,
        &invoice_path,
        Some(&fixture.token),
        None,
    )
    .await;
    let historical_invoice = body_json(historical_invoice).await;
    assert_eq!(historical_invoice["tax_total"], "32.00000000");
    assert_eq!(historical_invoice["tax_details"][0]["version"], 1);

    let mut credit_note_body = purchase_invoice_body(&fixture, third_party_id, rule_id);
    credit_note_body["idempotency_key"] = json!(format!("credit-{}", Uuid::new_v4()));
    credit_note_body["document_type"] = json!("purchase_credit_note");
    credit_note_body["document_number"] = json!(format!("SYN-CN-{}", Uuid::new_v4()));
    credit_note_body["related_document_id"] = json!(document_id.to_string());
    credit_note_body["lines"][0]["quantity"] = json!("1");
    let credit_note = request(
        &fixture.app,
        Method::POST,
        &documents_path,
        Some(&fixture.token),
        Some(credit_note_body),
    )
    .await;
    let credit_note_status = credit_note.status();
    let credit_note = body_json(credit_note).await;
    assert_eq!(
        credit_note_status,
        StatusCode::CREATED,
        "unexpected response: {credit_note}"
    );
    assert_eq!(credit_note["total"], "116.00000000");
    let credit_note_id = credit_note["id"].as_str().unwrap();
    for action in ["submit", "approve"] {
        let response = request(
            &fixture.app,
            Method::POST,
            &format!("{documents_path}/{credit_note_id}/{action}"),
            Some(&fixture.token),
            Some(json!({})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
    }
    let credit_post = request(
        &fixture.app,
        Method::POST,
        &format!("{documents_path}/{credit_note_id}/post"),
        Some(&fixture.token),
        Some(json!({"idempotency_key": format!("post-credit-{}", Uuid::new_v4())})),
    )
    .await;
    assert_eq!(credit_post.status(), StatusCode::OK);
    let adjusted_balance: String = sqlx::query_scalar(
        "SELECT balance::text FROM commercial_document_balances WHERE company_id = $1 AND document_id = $2",
    )
    .bind(fixture.company_id)
    .bind(document_id)
    .fetch_one(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(adjusted_balance, "116.00000000");
    let updated_purchase_book = request(
        &fixture.app,
        Method::GET,
        &purchase_book_path,
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(updated_purchase_book.status(), StatusCode::OK);
    let updated_purchase_book = body_json(updated_purchase_book).await;
    let credit_note_row = updated_purchase_book
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["document_id"] == credit_note_id)
        .unwrap();
    assert_eq!(credit_note_row["subtotal"], "-100.00000000");
    assert_eq!(credit_note_row["tax_total"], "-16.00000000");
    assert_eq!(credit_note_row["total"], "-116.00000000");
}

#[tokio::test]
async fn posting_a_sales_invoice_creates_receivable_and_sales_book_entries() {
    let fixture = fixture().await;
    let third_party_id = create_third_party(&fixture, json!(["customer"])).await;
    let tax_path = format!("/api/v1/companies/{}/tax-rules", fixture.company_id);
    let created_rule = request(
        &fixture.app,
        Method::POST,
        &tax_path,
        Some(&fixture.token),
        Some(tax_rule_revision_body(
            &fixture,
            "SYNTHETIC_SALES_TAX",
            "0.05",
            "synthetic-sales-v1",
            "sale",
            Some("Synthetic sales-tax test reference"),
        )),
    )
    .await;
    assert_eq!(created_rule.status(), StatusCode::CREATED);
    let rule_id = Uuid::parse_str(body_json(created_rule).await["id"].as_str().unwrap()).unwrap();
    let approved_rule = request(
        &fixture.app,
        Method::POST,
        &format!("{tax_path}/{rule_id}/approve"),
        Some(&fixture.token),
        Some(json!({"approval_note": "Synthetic sales rule approval"})),
    )
    .await;
    assert_eq!(approved_rule.status(), StatusCode::OK);

    let documents_path = format!(
        "/api/v1/companies/{}/commercial-documents",
        fixture.company_id
    );
    let created = request(
        &fixture.app,
        Method::POST,
        &documents_path,
        Some(&fixture.token),
        Some(sales_invoice_body(&fixture, third_party_id, rule_id)),
    )
    .await;
    let status = created.status();
    let created = body_json(created).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "unexpected response: {created}"
    );
    assert_eq!(created["subtotal"], "200.00000000");
    assert_eq!(created["tax_total"], "10.00000000");
    assert_eq!(created["total"], "210.00000000");
    let document_id = created["id"].as_str().unwrap();

    for action in ["submit", "approve"] {
        let response = request(
            &fixture.app,
            Method::POST,
            &format!("{documents_path}/{document_id}/{action}"),
            Some(&fixture.token),
            Some(json!({})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
    }
    let posted = request(
        &fixture.app,
        Method::POST,
        &format!("{documents_path}/{document_id}/post"),
        Some(&fixture.token),
        Some(json!({"idempotency_key": format!("post-sale-{}", Uuid::new_v4())})),
    )
    .await;
    let status = posted.status();
    let posted = body_json(posted).await;
    assert_eq!(status, StatusCode::OK, "unexpected response: {posted}");
    assert_eq!(posted["status"], "posted");
    let journal_entry_id = posted["journal_entry_id"].as_str().unwrap();
    let journal = request(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/v1/companies/{}/journal-entries/{journal_entry_id}",
            fixture.company_id
        ),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(journal.status(), StatusCode::OK);
    let journal = body_json(journal).await;
    assert_eq!(journal["total_debit"], "525");
    assert_eq!(journal["total_credit"], "525");

    let sales_book_path = format!(
        "/api/v1/companies/{}/sales-book?from=2026-01-01&to=2026-01-31",
        fixture.company_id
    );
    let sales_book = request(
        &fixture.app,
        Method::GET,
        &sales_book_path,
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(sales_book.status(), StatusCode::OK);
    let sales_book = body_json(sales_book).await;
    assert_eq!(sales_book.as_array().unwrap().len(), 1);
    assert_eq!(sales_book[0]["document_id"], document_id);
    assert_eq!(sales_book[0]["tax_total"], "10.00000000");

    let balance: Option<(String, String, String)> = sqlx::query_as(
        "SELECT direction, status, balance::text FROM commercial_document_balances WHERE company_id = $1 AND document_id = $2",
    )
    .bind(fixture.company_id)
    .bind(Uuid::parse_str(document_id).unwrap())
    .fetch_optional(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(
        balance,
        Some((
            "receivable".to_owned(),
            "open".to_owned(),
            "210.00000000".to_owned()
        ))
    );
}

#[tokio::test]
async fn partial_receipts_update_receivables_and_journals_once() {
    let fixture = fixture().await;
    let third_party_id = create_third_party(&fixture, json!(["customer"])).await;
    let document_id = create_posted_local_sales_invoice(&fixture, third_party_id).await;
    let treasury_account_id = create_treasury_account(&fixture, "Synthetic bank", "1191").await;
    let path = format!(
        "/api/v1/companies/{}/treasury-transactions",
        fixture.company_id
    );
    let idempotency_key = format!("receipt-{}", Uuid::new_v4());
    let body = json!({
        "idempotency_key": idempotency_key,
        "transaction_type": "receipt",
        "period_id": fixture.period_id,
        "transaction_date": "2026-01-20",
        "treasury_account_id": treasury_account_id,
        "destination_account_id": null,
        "third_party_id": third_party_id,
        "reference": "SYN-RECEIPT-001",
        "description": "Partial synthetic customer receipt",
        "amount": "75",
        "exchange_rate": "1",
        "applications": [{"document_id": document_id, "amount": "75"}]
    });

    let created = request(
        &fixture.app,
        Method::POST,
        &path,
        Some(&fixture.token),
        Some(body.clone()),
    )
    .await;
    let status = created.status();
    let created = body_json(created).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "unexpected response: {created}"
    );
    assert_eq!(created["transaction_type"], "receipt");
    assert_eq!(created["status"], "posted");
    assert_eq!(created["amount"], "75");
    let transaction_id = created["id"].as_str().unwrap().to_owned();
    let journal_entry_id = created["journal_entry_id"].as_str().unwrap().to_owned();

    let retry = request(
        &fixture.app,
        Method::POST,
        &path,
        Some(&fixture.token),
        Some(body),
    )
    .await;
    assert_eq!(retry.status(), StatusCode::OK);
    assert_eq!(body_json(retry).await["id"], transaction_id);

    let balance: (String, String) = sqlx::query_as(
        "SELECT status, balance::text FROM commercial_document_balances WHERE company_id = $1 AND document_id = $2",
    )
    .bind(fixture.company_id)
    .bind(document_id)
    .fetch_one(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(balance, ("partial".to_owned(), "135.00000000".to_owned()));

    let journal_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM journal_entries WHERE company_id = $1 AND source_treasury_transaction_id = $2",
    )
    .bind(fixture.company_id)
    .bind(Uuid::parse_str(&transaction_id).unwrap())
    .fetch_one(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(journal_count, 1);

    let journal = request(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/v1/companies/{}/journal-entries/{journal_entry_id}",
            fixture.company_id
        ),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(journal.status(), StatusCode::OK);
    let journal = body_json(journal).await;
    assert_eq!(journal["total_debit"], "75");
    assert_eq!(journal["total_credit"], "75");
    assert_eq!(journal["source_treasury_transaction_id"], transaction_id);

    let report = request(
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
    assert_eq!(report.status(), StatusCode::OK);
    let report = body_json(report).await;
    let sources = report["lines"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|line| line["source_entries"].as_array().unwrap())
        .collect::<Vec<_>>();
    assert!(
        sources
            .iter()
            .any(|source| { source["source_treasury_transaction_id"] == transaction_id })
    );
    assert!(
        sources
            .iter()
            .any(|source| source["source_document_id"] == document_id.to_string())
    );

    let mut overpayment = json!({
        "idempotency_key": format!("overpayment-{}", Uuid::new_v4()),
        "transaction_type": "receipt",
        "period_id": fixture.period_id,
        "transaction_date": "2026-01-20",
        "treasury_account_id": treasury_account_id,
        "destination_account_id": null,
        "third_party_id": third_party_id,
        "reference": "SYN-RECEIPT-002",
        "description": "Must not over-apply",
        "amount": "136",
        "exchange_rate": "1",
        "applications": [{"document_id": document_id, "amount": "136"}]
    });
    let rejected = request(
        &fixture.app,
        Method::POST,
        &path,
        Some(&fixture.token),
        Some(overpayment.take()),
    )
    .await;
    assert_eq!(rejected.status(), StatusCode::CONFLICT);

    let other_company_accounts = request(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/v1/companies/{}/treasury-accounts",
            fixture.other_company_id
        ),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(other_company_accounts.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn transfers_between_treasury_accounts_create_balanced_linked_entries() {
    let fixture = fixture().await;
    let source_account = create_treasury_account(&fixture, "Synthetic source bank", "1192").await;
    let destination_account =
        create_treasury_account(&fixture, "Synthetic destination bank", "1193").await;
    let path = format!(
        "/api/v1/companies/{}/treasury-transactions",
        fixture.company_id
    );
    let response = request(
        &fixture.app,
        Method::POST,
        &path,
        Some(&fixture.token),
        Some(json!({
            "idempotency_key": format!("transfer-{}", Uuid::new_v4()),
            "transaction_type": "transfer",
            "period_id": fixture.period_id,
            "transaction_date": "2026-01-21",
            "treasury_account_id": source_account,
            "destination_account_id": destination_account,
            "third_party_id": null,
            "reference": "SYN-TRANSFER-001",
            "description": "Synthetic bank transfer",
            "amount": "30",
            "exchange_rate": "1",
            "applications": []
        })),
    )
    .await;
    let status = response.status();
    let response = body_json(response).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "unexpected response: {response}"
    );
    assert_eq!(response["status"], "posted");
    assert_eq!(response["functional_amount"], "30");
    assert_eq!(response["applications"].as_array().unwrap().len(), 0);

    let accounts = request(
        &fixture.app,
        Method::GET,
        &format!("/api/v1/companies/{}/treasury-accounts", fixture.company_id),
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(accounts.status(), StatusCode::OK);
    let accounts = body_json(accounts).await;
    let source = accounts
        .as_array()
        .unwrap()
        .iter()
        .find(|account| account["id"] == source_account.to_string())
        .unwrap();
    let destination = accounts
        .as_array()
        .unwrap()
        .iter()
        .find(|account| account["id"] == destination_account.to_string())
        .unwrap();
    assert_eq!(source["balance"], "-30");
    assert_eq!(source["ledger_balance"], "-30");
    assert_eq!(destination["balance"], "30");
    assert_eq!(destination["ledger_balance"], "30");
}

#[tokio::test]
async fn credit_notes_without_originals_and_cross_company_records_are_rejected() {
    let fixture = fixture().await;
    let third_party_id = create_third_party(&fixture, json!(["supplier"])).await;
    let documents_path = format!(
        "/api/v1/companies/{}/commercial-documents",
        fixture.company_id
    );
    let invalid_credit_note = request(
        &fixture.app,
        Method::POST,
        &documents_path,
        Some(&fixture.token),
        Some(json!({
            "idempotency_key": "credit-without-original",
            "document_type": "purchase_credit_note",
            "document_number": "SYN-CN-001",
            "third_party_id": third_party_id,
            "control_account_id": fixture.payable_account_id,
            "related_document_id": null,
            "period_id": fixture.period_id,
            "issued_on": "2026-01-10",
            "received_on": "2026-01-11",
            "due_on": "2026-01-31",
            "accounting_date": "2026-01-11",
            "currency_code": "VES",
            "exchange_rate": "1",
            "description": "Synthetic credit note",
            "lines": [{
                "description": "Consulting service correction",
                "quantity": "1",
                "unit_price": "10",
                "discount": "0",
                "account_id": fixture.expense_account_id,
                "tax_rule_id": null
            }]
        })),
    )
    .await;
    assert_eq!(
        invalid_credit_note.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let listed = format!(
        "/api/v1/companies/{}/commercial-documents",
        fixture.other_company_id
    );
    let cross_company = request(
        &fixture.app,
        Method::GET,
        &listed,
        Some(&fixture.token),
        None,
    )
    .await;
    assert_eq!(cross_company.status(), StatusCode::NOT_FOUND);
}
