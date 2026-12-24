#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

//! Verification at the branch (DNK-82), against a fake Runtime that answers the lookup, the
//! screening and the verified evaluation as the real one would, through its decisions.

mod support;

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use donka_db::PgPool;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use support::*;
use uuid::Uuid;

const GRACE: &str = "grace@bank.example";
const VERA: &str = "vera@bank.example";

/// What the fake Runtime was asked, and whether it refuses tokens.
#[derive(Default)]
struct Calls {
    seen: Vec<(String, String, String, Value)>,
    refuse: bool,
}

type Shared = Arc<Mutex<Calls>>;

async fn evaluate(
    State(calls): State<Shared>,
    Path((project, key)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let token = headers
        .get("x-access-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let _reference = headers
        .get("x-donka-reference")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let context = body["context"].clone();
    let refuse = {
        let mut calls = calls.lock().unwrap();
        calls
            .seen
            .push((project.clone(), key.clone(), token.clone(), context.clone()));
        calls.refuse
    };
    if refuse || !token.starts_with("dnk_") {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Invalid X-Access-Token Header" })),
        );
    }
    let details = json!({ "releaseId": "release-from-runtime" });
    let result = match key.as_str() {
        "customer-lookup" if context["customerNumber"] == "C-1" => {
            json!({ "applicant": { "monthlyIncome": 380000 } })
        }
        "customer-lookup" => json!({ "found": false }),
        "screening" => json!({ "hit": context["applicant"]["name"] == "Blocked" }),
        "limit" => json!({ "output": context["input"] }),
        _ => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "message": "not found" })),
            )
        }
    };
    (
        StatusCode::OK,
        Json(json!({ "details": details, "result": result, "performance": "1ms" })),
    )
}

/// A fake Runtime on a free port: its address and what it was asked.
async fn fake_runtime() -> (String, Shared) {
    let calls: Shared = Arc::default();
    let router = Router::new()
        .route("/api/projects/{project}/evaluate/{*key}", post(evaluate))
        .with_state(calls.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (format!("http://{address}"), calls)
}

async fn call(
    app: &TestApp,
    method: &str,
    path: &str,
    body: Option<Value>,
    session: &str,
) -> Reply {
    send(
        &app.router,
        request(
            method,
            &format!("{BASE}{path}"),
            body.as_ref(),
            Some(session),
        ),
    )
    .await
}

fn table() -> Value {
    let path = format!(
        "{}/../../crates/engine/tests/fixtures/table.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A project whose release 1.0.0 (`limit`) is live on staging, and a request sent from
/// Fieldkit for it. Returns (admin session, project id, request id).
async fn requested(app: &TestApp) -> (String, String, String) {
    let admin = signed_in_admin(app).await;
    let p = call(
        app,
        "POST",
        "/projects",
        Some(json!({ "key": "credit-pme", "name": "Crédit PME" })),
        &admin,
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let d = call(
        app,
        "POST",
        &format!("/projects/{p}/decisions"),
        Some(json!({ "key": "limit", "content": table() })),
        &admin,
    )
    .await;
    assert_eq!(d.status, StatusCode::CREATED, "{}", d.body);
    let version = call(
        app,
        "POST",
        &format!(
            "/projects/{p}/decisions/{}/versions",
            d.body["id"].as_str().unwrap()
        ),
        Some(json!({ "message": "First", "revision": 1 })),
        &admin,
    )
    .await;
    assert_eq!(version.status, StatusCode::CREATED, "{}", version.body);
    let release = call(
        app,
        "POST",
        &format!("/projects/{p}/releases"),
        Some(json!({ "bump": "major", "notes": "First release" })),
        &admin,
    )
    .await;
    let rid = release.body["id"].as_str().unwrap().to_owned();
    let deployed = call(
        app,
        "POST",
        &format!("/projects/{p}/environments/staging/deployments"),
        Some(json!({ "releaseId": rid })),
        &admin,
    )
    .await;
    assert_eq!(deployed.status, StatusCode::ACCEPTED, "{}", deployed.body);
    app.releases.publish_due().await.unwrap();
    let token = call(
        app,
        "POST",
        "/decision-log/tokens",
        Some(json!({ "environment": "staging", "name": "fieldkit" })),
        &admin,
    )
    .await
    .body["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let body = json!({
        "releaseId": rid,
        "decisionKey": "limit",
        "reference": "FK-VERIFY-1",
        "mode": "self_service",
        "answers": { "input": 12, "applicant": { "monthlyIncome": 450000, "name": "Ada" } },
        "result": { "output": 10 },
        "outcome": "favourable",
        "locale": "en"
    });
    let sent = send(
        &app.router,
        Request::post(format!("{BASE}/intake/requests"))
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(sent.status, StatusCode::OK, "{}", sent.body);
    (admin, p, sent.body["id"].as_str().unwrap().to_owned())
}

async fn member(app: &TestApp, admin: &str, p: &str, email: &str, role: &str) -> String {
    let session = signed_in_user(app, email, false).await;
    let added = call(
        app,
        "POST",
        &format!("/projects/{p}/members"),
        Some(json!({ "email": email, "role": role })),
        admin,
    )
    .await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.body);
    session
}

fn settings() -> Value {
    json!({
        "decisionKey": "limit",
        "checklist": [
            { "key": "id", "label": "Identity card", "required": true, "expires": true },
            { "key": "payslip", "label": "Last three payslips", "required": true }
        ],
        "gapPercent": 10,
        "secondPerson": true,
        "lookupDecision": "customer-lookup",
        "screeningDecision": "screening"
    })
}

fn verified(income: i64, name: &str) -> Value {
    json!({ "verified": { "input": 12, "applicant": { "monthlyIncome": income, "name": name } } })
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn an_officer_verifies_a_request_and_a_second_person_confirms_the_override(db: PgPool) {
    let (runtime, calls) = fake_runtime().await;
    let app = with_runtime_at(db, &runtime);
    let (admin, p, id) = requested(&app).await;
    let base = format!("/projects/{p}/requests/{id}/verification");

    // Without settings, Studio holds no token for the Runtime yet.
    let early = call(&app, "POST", &base, Some(verified(380000, "Ada")), &admin).await;
    assert_error(&early, StatusCode::CONFLICT, "VERIFICATION_TOKEN_MISSING");

    let grace = member(&app, &admin, &p, GRACE, "editor").await;
    let refused = call(
        &app,
        "PUT",
        &format!("/projects/{p}/verification-settings"),
        Some(settings()),
        &grace,
    )
    .await;
    assert_error(&refused, StatusCode::FORBIDDEN, "FORBIDDEN");
    let saved = call(
        &app,
        "PUT",
        &format!("/projects/{p}/verification-settings"),
        Some(settings()),
        &admin,
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    assert_eq!(saved.body["checklist"].as_array().unwrap().len(), 2);
    let listed = call(
        &app,
        "GET",
        &format!("/projects/{p}/verification-settings"),
        None,
        &grace,
    )
    .await;
    assert_eq!(listed.body[0]["lookupDecision"], "customer-lookup");
    // The token is listed with the project's staging tokens, where an owner can revoke it.
    let tokens = call(
        &app,
        "GET",
        &format!("/projects/{p}/environments/staging/tokens"),
        None,
        &admin,
    )
    .await;
    assert!(
        tokens.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "Studio verification"),
        "{}",
        tokens.body
    );
    // Saving again issues no second token.
    call(
        &app,
        "PUT",
        &format!("/projects/{p}/verification-settings"),
        Some(settings()),
        &admin,
    )
    .await;
    let again = call(
        &app,
        "GET",
        &format!("/projects/{p}/environments/staging/tokens"),
        None,
        &admin,
    )
    .await;
    let studio_tokens = again.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["name"] == "Studio verification")
        .count();
    assert_eq!(studio_tokens, 1);

    // The customer is found in the core banking system; an unknown number finds nobody.
    let found = call(
        &app,
        "POST",
        &format!("{base}/lookup"),
        Some(json!({ "customerNumber": "C-1" })),
        &grace,
    )
    .await;
    assert_eq!(found.status, StatusCode::OK, "{}", found.body);
    assert_eq!(found.body["found"], true);
    assert_eq!(found.body["fields"]["applicant"]["monthlyIncome"], 380000);
    let nobody = call(
        &app,
        "POST",
        &format!("{base}/lookup"),
        Some(json!({ "customerNumber": "C-0" })),
        &grace,
    )
    .await;
    assert_eq!(nobody.body["found"], false);

    // One document of two: the payslip is missing.
    let docs = call(
        &app,
        "PUT",
        &format!("{base}/documents"),
        Some(json!([{ "key": "id", "received": true, "expiresOn": "2030-01-01" }])),
        &grace,
    )
    .await;
    assert_eq!(docs.status, StatusCode::OK, "{}", docs.body);
    assert_eq!(docs.body["missingDocuments"], json!(["payslip"]));
    let unknown = call(
        &app,
        "PUT",
        &format!("{base}/documents"),
        Some(json!([{ "key": "passport", "received": true }])),
        &grace,
    )
    .await;
    assert_error(&unknown, StatusCode::BAD_REQUEST, "INVALID_REQUEST");

    // A viewer reads, never verifies.
    let vera = member(&app, &admin, &p, VERA, "viewer").await;
    let viewer = call(&app, "POST", &base, Some(verified(380000, "Ada")), &vera).await;
    assert_error(&viewer, StatusCode::FORBIDDEN, "FORBIDDEN");

    // The verified income is 15.6 % below the declared one, and a document is missing.
    let review = call(&app, "POST", &base, Some(verified(380000, "Ada")), &grace).await;
    assert_eq!(review.status, StatusCode::OK, "{}", review.body);
    assert_eq!(review.body["state"], "review");
    assert_eq!(review.body["result"], json!({ "output": 12 }));
    assert_eq!(review.body["releaseId"], "release-from-runtime");
    assert_eq!(review.body["screening"], json!({ "hit": false }));
    let gaps = review.body["gaps"].as_array().unwrap();
    assert_eq!(gaps.len(), 1, "{}", review.body);
    assert_eq!(gaps[0]["path"], "applicant.monthlyIncome");
    assert_eq!(gaps[0]["percent"], 15.6);
    assert_eq!(gaps[0]["exceeds"], true);
    let queue = call(
        &app,
        "GET",
        &format!("/projects/{p}/requests"),
        None,
        &grace,
    )
    .await;
    assert_eq!(queue.body["items"][0]["status"], "in_verification");

    // The Runtime was asked with Studio's token and the request's reference.
    {
        let calls = calls.lock().unwrap();
        let (project, key, token, _) = calls.seen.last().unwrap();
        assert_eq!(project, "credit-pme");
        assert_eq!(key, "limit");
        assert!(token.starts_with("dnk_"));
        assert!(calls
            .seen
            .iter()
            .any(|(_, key, _, context)| key == "screening"
                && context["applicant"]["monthlyIncome"] == 380000));
    }

    // Both documents, and an income within 10 %: it passes.
    call(
        &app,
        "PUT",
        &format!("{base}/documents"),
        Some(json!([
            { "key": "id", "received": true, "expiresOn": "2030-01-01" },
            { "key": "payslip", "received": true }
        ])),
        &grace,
    )
    .await;
    let passed = call(&app, "POST", &base, Some(verified(440000, "Ada")), &grace).await;
    assert_eq!(passed.body["state"], "passed", "{}", passed.body);
    assert_eq!(passed.body["gaps"][0]["exceeds"], false);

    // An override needs a reason, then a second person.
    let no_reason = call(
        &app,
        "POST",
        &format!("{base}/override"),
        Some(json!({ "outcome": "unfavourable", "reason": " " })),
        &grace,
    )
    .await;
    assert_error(&no_reason, StatusCode::BAD_REQUEST, "INVALID_REQUEST");
    let overridden = call(
        &app,
        "POST",
        &format!("{base}/override"),
        Some(json!({ "outcome": "unfavourable", "reason": "The employer did not confirm the contract" })),
        &grace,
    )
    .await;
    assert_eq!(overridden.status, StatusCode::OK, "{}", overridden.body);
    assert_eq!(overridden.body["state"], "pending_confirmation");
    assert_eq!(overridden.body["overrideOutcome"], "unfavourable");
    let same = call(&app, "POST", &format!("{base}/confirm"), None, &grace).await;
    assert_error(&same, StatusCode::CONFLICT, "SECOND_PERSON_NEEDED");
    let confirmed = call(&app, "POST", &format!("{base}/confirm"), None, &admin).await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.body);
    assert_eq!(confirmed.body["state"], "overridden");
    assert!(confirmed.body["overrideConfirmedBy"].is_string());
    let twice = call(&app, "POST", &format!("{base}/confirm"), None, &admin).await;
    assert_error(&twice, StatusCode::CONFLICT, "NOTHING_TO_CONFIRM");

    // The request comes back with its verification, the override's reason sealed with it.
    let opened = call(
        &app,
        "GET",
        &format!("/projects/{p}/requests/{id}"),
        None,
        &vera,
    )
    .await;
    assert_eq!(opened.body["verification"]["state"], "overridden");
    assert_eq!(
        opened.body["verification"]["overrideReason"],
        "The employer did not confirm the contract"
    );
    assert_eq!(opened.body["verification"]["customerNumber"], "C-1");
    assert_eq!(
        opened.body["verification"]["settings"]["secondPerson"],
        true
    );

    // The pre-assessment sheet.
    let sheet = send(
        &app.router,
        request(
            "GET",
            &format!("{BASE}{base}/sheet?language=fr"),
            None,
            Some(&vera),
        ),
    )
    .await;
    assert_eq!(sheet.status, StatusCode::OK);
    assert!(sheet.body.as_str().unwrap().starts_with("%PDF"));

    let audit = call(
        &app,
        "GET",
        &format!("/projects/{p}/audit?limit=100"),
        None,
        &admin,
    )
    .await;
    let actions: Vec<&str> = audit.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    for action in [
        "verification_settings.changed",
        "intake_customer.looked_up",
        "intake_documents.recorded",
        "intake_request.verified",
        "intake_request.overridden",
        "intake_override.confirmed",
        "intake_sheet.exported",
    ] {
        assert!(actions.contains(&action), "{action} in {actions:?}");
    }
    // The customer number never lands in the audit trail in clear.
    assert!(!audit.body.to_string().contains("C-1\""), "{}", audit.body);
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_screening_match_goes_to_compliance_which_only_owners_override(db: PgPool) {
    let (runtime, calls) = fake_runtime().await;
    let app = with_runtime_at(db, &runtime);
    let (admin, p, id) = requested(&app).await;
    let base = format!("/projects/{p}/requests/{id}/verification");
    let mut body = settings();
    body["secondPerson"] = json!(false);
    call(
        &app,
        "PUT",
        &format!("/projects/{p}/verification-settings"),
        Some(body),
        &admin,
    )
    .await;
    let grace = member(&app, &admin, &p, GRACE, "editor").await;

    let hit = call(
        &app,
        "POST",
        &base,
        Some(verified(450000, "Blocked")),
        &grace,
    )
    .await;
    assert_eq!(hit.status, StatusCode::OK, "{}", hit.body);
    assert_eq!(hit.body["state"], "compliance");
    assert!(hit.body["result"].is_null(), "no evaluation after a match");
    assert!(
        !calls
            .lock()
            .unwrap()
            .seen
            .iter()
            .any(|(_, key, _, _)| key == "limit"),
        "the release was not asked"
    );
    let editor = call(
        &app,
        "POST",
        &format!("{base}/override"),
        Some(json!({ "outcome": "review", "reason": "Namesake" })),
        &grace,
    )
    .await;
    assert_error(&editor, StatusCode::FORBIDDEN, "FORBIDDEN");
    let owner = call(
        &app,
        "POST",
        &format!("{base}/override"),
        Some(json!({ "outcome": "review", "reason": "A namesake, checked with compliance" })),
        &admin,
    )
    .await;
    assert_eq!(owner.body["state"], "overridden", "{}", owner.body);

    let audit = call(
        &app,
        "GET",
        &format!("/projects/{p}/audit?limit=100"),
        None,
        &admin,
    )
    .await;
    assert!(audit
        .body
        .to_string()
        .contains("intake_request.screening_hit"));

    // A revoked token, or one the Runtime refuses, says so.
    calls.lock().unwrap().refuse = true;
    let refused = call(&app, "POST", &base, Some(verified(450000, "Ada")), &grace).await;
    assert_error(&refused, StatusCode::CONFLICT, "VERIFICATION_TOKEN_REFUSED");
    calls.lock().unwrap().refuse = false;

    // A decision the Runtime does not serve.
    let mut missing = settings();
    missing["lookupDecision"] = json!("absent");
    call(
        &app,
        "PUT",
        &format!("/projects/{p}/verification-settings"),
        Some(missing),
        &admin,
    )
    .await;
    let absent = call(
        &app,
        "POST",
        &format!("{base}/lookup"),
        Some(json!({ "customerNumber": "C-1" })),
        &grace,
    )
    .await;
    assert_error(&absent, StatusCode::CONFLICT, "DECISION_NOT_SERVED");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn without_a_runtime_address_nothing_is_verified(db: PgPool) {
    let app = with_database(db);
    let (admin, p, id) = requested(&app).await;
    let saved = call(
        &app,
        "PUT",
        &format!("/projects/{p}/verification-settings"),
        Some(settings()),
        &admin,
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let base = format!("/projects/{p}/requests/{id}/verification");
    let reply = call(&app, "POST", &base, Some(verified(380000, "Ada")), &admin).await;
    assert_error(&reply, StatusCode::CONFLICT, "RUNTIME_NOT_CONFIGURED");
    let mut no_lookup = settings();
    no_lookup["lookupDecision"] = Value::Null;
    call(
        &app,
        "PUT",
        &format!("/projects/{p}/verification-settings"),
        Some(no_lookup),
        &admin,
    )
    .await;
    let lookup = call(
        &app,
        "POST",
        &format!("{base}/lookup"),
        Some(json!({ "customerNumber": "C-1" })),
        &admin,
    )
    .await;
    assert_error(&lookup, StatusCode::CONFLICT, "LOOKUP_NOT_CONFIGURED");
    let early = call(
        &app,
        "POST",
        &format!("{base}/override"),
        Some(json!({ "outcome": "review", "reason": "x" })),
        &admin,
    )
    .await;
    assert_error(&early, StatusCode::CONFLICT, "NOT_OVERRIDABLE");
    let bad = call(
        &app,
        "PUT",
        &format!("/projects/{p}/verification-settings"),
        Some(json!({ "decisionKey": "limit", "gapPercent": 2000 })),
        &admin,
    )
    .await;
    assert_error(&bad, StatusCode::BAD_REQUEST, "INVALID_REQUEST");
    let _ = Uuid::nil();
}
