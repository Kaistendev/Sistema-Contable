#![cfg(feature = "postgres-integration")]

use accounting_api::{ApiState, hash_password, router};
use accounting_infrastructure::PgStore;
use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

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

#[tokio::test]
async fn phase_one_api_enforces_company_isolation_and_atomic_configuration() {
    let database_url = std::env::var("TEST_DATABASE_URL")
        .expect("set TEST_DATABASE_URL to an isolated disposable PostgreSQL database");
    let store = PgStore::connect(&database_url).await.unwrap();
    store.migrate().await.unwrap();
    let pool = store.pool().clone();
    let organization_id = Uuid::new_v4();
    let user_id = Uuid::new_v4();
    let unauthorized_user_id = Uuid::new_v4();
    let company_a = Uuid::new_v4();
    let company_b = Uuid::new_v4();
    let role_id = Uuid::new_v4();
    let email = format!("integration-{}@example.test", Uuid::new_v4());
    let unauthorized_email = format!("integration-{}@example.test", Uuid::new_v4());
    let password = "integration password 2026";
    let password_hash = hash_password(password).unwrap();

    sqlx::query("INSERT INTO organizations (id, name) VALUES ($1, $2)")
        .bind(organization_id)
        .bind("Synthetic integration organization")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO users (id, email, display_name, password_hash) VALUES ($1, $2, $3, $4), ($5, $6, $7, $4)")
        .bind(user_id)
        .bind(&email)
        .bind("Authorized test user")
        .bind(&password_hash)
        .bind(unauthorized_user_id)
        .bind(&unauthorized_email)
        .bind("Unauthorized test user")
        .execute(&pool)
        .await
        .unwrap();
    for member_id in [user_id, unauthorized_user_id] {
        sqlx::query(
            "INSERT INTO organization_memberships (organization_id, user_id) VALUES ($1, $2)",
        )
        .bind(organization_id)
        .bind(member_id)
        .execute(&pool)
        .await
        .unwrap();
    }
    for company_id in [company_a, company_b] {
        sqlx::query("INSERT INTO companies (id, organization_id, legal_name) VALUES ($1, $2, $3)")
            .bind(company_id)
            .bind(organization_id)
            .bind(format!("Synthetic company {company_id}"))
            .execute(&pool)
            .await
            .unwrap();
    }

    let permissions = [
        "company.view",
        "company.members.manage",
        "company.roles.manage",
        "company.currencies.manage",
        "company.fiscal_years.manage",
        "company.periods.manage",
        "company.periods.close",
        "company.periods.reopen",
        "company.accounts.view",
        "company.accounts.manage",
        "company.audit.view",
    ];
    for permission in permissions {
        sqlx::query("INSERT INTO permissions (code, description) VALUES ($1, $1) ON CONFLICT (code) DO NOTHING")
            .bind(permission)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO roles (id, organization_id, code, name) VALUES ($1, $2, $3, $4)")
        .bind(role_id)
        .bind(organization_id)
        .bind("integration_role")
        .bind("Integration test role")
        .execute(&pool)
        .await
        .unwrap();
    for permission in permissions {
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
        .bind(company_a)
        .bind(user_id)
        .bind(role_id)
        .execute(&pool)
        .await
        .unwrap();

    let app = router(ApiState::new(pool.clone()));
    let token = login(&app, &email, password).await;
    let unauthorized_token = login(&app, &unauthorized_email, password).await;

    let allowed = request(
        &app,
        Method::GET,
        &format!("/api/v1/companies/{company_a}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(allowed.status(), StatusCode::OK);

    let cross_company = request(
        &app,
        Method::GET,
        &format!("/api/v1/companies/{company_b}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(cross_company.status(), StatusCode::NOT_FOUND);

    let unassigned_user = request(
        &app,
        Method::GET,
        &format!("/api/v1/companies/{company_a}"),
        Some(&unauthorized_token),
        None,
    )
    .await;
    assert_eq!(unassigned_user.status(), StatusCode::NOT_FOUND);

    let company_path = format!("/api/v1/companies/{company_a}");
    let (authorized_client, unauthorized_client) = tokio::join!(
        request(&app, Method::GET, &company_path, Some(&token), None,),
        request(
            &app,
            Method::GET,
            &company_path,
            Some(&unauthorized_token),
            None,
        ),
    );
    assert_eq!(authorized_client.status(), StatusCode::OK);
    assert_eq!(unauthorized_client.status(), StatusCode::NOT_FOUND);

    let configured_currencies = request(
        &app,
        Method::PUT,
        &format!("/api/v1/companies/{company_a}/currencies"),
        Some(&token),
        Some(json!({
            "functional_currency_code": "AAA",
            "currencies": [
                {"currency_code": "AAA", "name": "Synthetic A", "enabled": true},
                {"currency_code": "BBB", "name": "Synthetic B", "enabled": true}
            ]
        })),
    )
    .await;
    assert_eq!(configured_currencies.status(), StatusCode::OK);
    let currencies = body_json(configured_currencies).await;
    assert_eq!(currencies.as_array().unwrap().len(), 2);
    assert!(
        currencies
            .as_array()
            .unwrap()
            .iter()
            .any(|currency| currency["is_functional"] == true)
    );

    let year_response = request(
        &app,
        Method::POST,
        &format!("/api/v1/companies/{company_a}/fiscal-years"),
        Some(&token),
        Some(json!({"name":"FY-2026","start_date":"2026-01-01","end_date":"2026-12-31"})),
    )
    .await;
    assert_eq!(year_response.status(), StatusCode::CREATED);
    let year_id = body_json(year_response).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/api/v1/companies/{company_a}/fiscal-years/{year_id}/periods");
    let period_body = json!({"name":"January","start_date":"2026-01-01","end_date":"2026-01-31"});
    let (first_period, second_period) = tokio::join!(
        request(
            &app,
            Method::POST,
            &path,
            Some(&token),
            Some(period_body.clone())
        ),
        request(&app, Method::POST, &path, Some(&token), Some(period_body)),
    );
    let statuses = [first_period.status(), second_period.status()];
    assert!(statuses.contains(&StatusCode::CREATED));
    assert!(statuses.contains(&StatusCode::CONFLICT));
    let created_period = if first_period.status() == StatusCode::CREATED {
        first_period
    } else {
        second_period
    };
    let period_id = body_json(created_period).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let close = request(
        &app,
        Method::POST,
        &format!("/api/v1/companies/{company_a}/periods/{period_id}/close"),
        Some(&token),
        Some(json!({"reason":"Synthetic integration close"})),
    )
    .await;
    assert_eq!(close.status(), StatusCode::OK);
    assert_eq!(body_json(close).await["status"], "closed");
    let reopen = request(
        &app,
        Method::POST,
        &format!("/api/v1/companies/{company_a}/periods/{period_id}/reopen"),
        Some(&token),
        Some(json!({"reason":"Synthetic integration review"})),
    )
    .await;
    assert_eq!(reopen.status(), StatusCode::OK);
    assert_eq!(body_json(reopen).await["status"], "open");
    let audit = request(
        &app,
        Method::GET,
        &format!("/api/v1/companies/{company_a}/audit-events?limit=100"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(audit.status(), StatusCode::OK);
    let actions = body_json(audit).await;
    assert!(
        actions
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["action"] == "accounting_period.closed")
    );
    assert!(
        actions
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["action"] == "accounting_period.reopened")
    );

    let group_account_b = Uuid::new_v4();
    sqlx::query("INSERT INTO chart_accounts (id, company_id, code, name, account_class, normal_balance, allows_posting) VALUES ($1, $2, '900', 'Other company group', 'synthetic', 'debit', FALSE)")
        .bind(group_account_b)
        .bind(company_b)
        .execute(&pool)
        .await
        .unwrap();
    let cross_reference = request(
        &app,
        Method::POST,
        &format!("/api/v1/companies/{company_a}/accounts"),
        Some(&token),
        Some(json!({
            "parent_account_id": group_account_b,
            "code": "1001",
            "name": "Synthetic child",
            "account_class": "synthetic",
            "normal_balance": "debit",
            "allows_posting": true
        })),
    )
    .await;
    assert_eq!(cross_reference.status(), StatusCode::NOT_FOUND);

    let group_account_a = request(
        &app,
        Method::POST,
        &format!("/api/v1/companies/{company_a}/accounts"),
        Some(&token),
        Some(json!({
            "code": "100",
            "name": "Synthetic group",
            "account_class": "synthetic",
            "normal_balance": "debit",
            "allows_posting": false
        })),
    )
    .await;
    assert_eq!(group_account_a.status(), StatusCode::CREATED);
    let group_id = body_json(group_account_a).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let child_account = request(
        &app,
        Method::POST,
        &format!("/api/v1/companies/{company_a}/accounts"),
        Some(&token),
        Some(json!({
            "parent_account_id": group_id,
            "code": "1001",
            "name": "Synthetic child",
            "account_class": "synthetic",
            "normal_balance": "debit",
            "allows_posting": true
        })),
    )
    .await;
    assert_eq!(child_account.status(), StatusCode::CREATED);

    let duplicate_account = request(
        &app,
        Method::POST,
        &format!("/api/v1/companies/{company_a}/accounts"),
        Some(&token),
        Some(json!({
            "code": "100",
            "name": "Duplicate synthetic group",
            "account_class": "synthetic",
            "normal_balance": "debit",
            "allows_posting": false
        })),
    )
    .await;
    assert_eq!(duplicate_account.status(), StatusCode::CONFLICT);

    let direct_cross_reference = sqlx::query(
        "INSERT INTO chart_accounts (id, company_id, parent_account_id, code, name, account_class, normal_balance) \
         VALUES ($1, $2, $3, '9999', 'Invalid cross-company reference', 'synthetic', 'debit')",
    )
    .bind(Uuid::new_v4())
    .bind(company_a)
    .bind(group_account_b)
    .execute(&pool)
    .await
    .unwrap_err();
    let database_code = direct_cross_reference
        .as_database_error()
        .and_then(|error| error.code())
        .map(|code| code.to_string());
    assert_eq!(database_code.as_deref(), Some("23503"));

    pool.close().await;
}
