#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

//! Documents read section by section before drafting (DNK-122): an editor starts a reading,
//! members follow it, an editor confirms the data, and a proposal asked with the reading is
//! drafted with the agreed contract. The model is a fake OpenAI-compatible endpoint that answers
//! by the kind of request.

mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use donka_app::auth::{CSRF_HEADER, SESSION_COOKIE};
use donka_db::PgPool;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use support::*;

const EDDIE: &str = "eddie@bank.example";
const VERA: &str = "vera@bank.example";
const POLICY: &str = include_str!("../../../crates/authoring/eval/credit/policy.md");
const GOOD: &str = include_str!("../../../crates/authoring/tests/recorded/credit-good.json");
const REQUEST: &str = "Create the salary loan eligibility decision from the policy.";
const SECTION: &str = r#"{"rules":[{"condition":"the applicant is under 21","action":"decline"}],"data":[{"name":"applicant.age","type":"integer","unit":"years","description":"Age"}]}"#;
/// The rules grouped into two decisions, with a conflict between the first two (DNK-123).
const GROUPING: &str = r#"{"decisions":[{"name":"Eligibility","rules":[1,2]},{"name":"Term","rules":[3]}],"conflicts":[{"text":"Two sections set the minimum age","rules":[1,2]}],"gaps":[{"text":"Nothing says what happens to self-employed applicants","rules":[]}]}"#;

/// A fake model: a section's reading gets SECTION, a proposal GOOD; it records each request.
async fn model() -> (Arc<Mutex<Vec<Value>>>, String) {
    use axum::routing::post;
    let sent: Arc<Mutex<Vec<Value>>> = Default::default();
    let kept = sent.clone();
    let app = axum::Router::new().route(
        "/v1/chat/completions",
        post(move |axum::Json(body): axum::Json<Value>| {
            let kept = kept.clone();
            async move {
                let text = match body["response_format"]["json_schema"]["name"].as_str() {
                    Some("section") => SECTION,
                    Some("decisions") => GROUPING,
                    _ => GOOD,
                };
                kept.lock().unwrap().push(body);
                axum::Json(json!({
                    "model": "qwen3:8b",
                    "choices": [{ "index": 0, "finish_reason": "stop",
                        "message": { "role": "assistant", "content": text } }],
                    "usage": { "prompt_tokens": 500, "completion_tokens": 100 }
                }))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (sent, url)
}

async fn assisted(db: PgPool) -> (TestApp, Arc<Mutex<Vec<Value>>>) {
    let (sent, url) = model().await;
    let app = with_explainer(
        db,
        donka_explain::Settings {
            url,
            api_key: "ollama".into(),
            protocol: donka_explain::Protocol::OpenAi,
            model: "qwen3:8b".into(),
            timeout: std::time::Duration::from_secs(10),
            fallbacks: false,
        },
    );
    (app, sent)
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

/// A project with an editor (Eddie) and a viewer (Vera), and the credit policy in its library
/// as `policy.md`. Returns Eddie's and Vera's sessions, the project and the document.
async fn project(app: &TestApp) -> (String, String, String, String) {
    let admin = signed_in_admin(app).await;
    let p = call(
        app,
        "POST",
        "/projects",
        Some(json!({ "key": "credit", "name": "Credit" })),
        &admin,
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let eddie = signed_in_user(app, EDDIE, false).await;
    let vera = signed_in_user(app, VERA, false).await;
    for (email, role) in [(EDDIE, "editor"), (VERA, "viewer")] {
        let added = call(
            app,
            "POST",
            &format!("/projects/{p}/members"),
            Some(json!({ "email": email, "role": role })),
            &admin,
        )
        .await;
        assert_eq!(added.status, StatusCode::CREATED, "{}", added.body);
    }
    let req = Request::post(format!("{BASE}/projects/{p}/documents?name=policy.md"))
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(CSRF_HEADER, "1")
        .header(header::COOKIE, format!("{SESSION_COOKIE}={eddie}"))
        .body(Body::from(POLICY.as_bytes().to_vec()))
        .unwrap();
    let uploaded = send(&app.router, req).await;
    assert_eq!(uploaded.status, StatusCode::CREATED, "{}", uploaded.body);
    let document = uploaded.body["documentId"].as_str().unwrap().to_owned();
    (eddie, vera, p, document)
}

/// Reads the proposal until it is no longer drafting.
async fn drafted(app: &TestApp, p: &str, id: &str, session: &str) -> Value {
    for _ in 0..200 {
        let read = call(
            app,
            "GET",
            &format!("/projects/{p}/proposals/{id}"),
            None,
            session,
        )
        .await;
        assert_eq!(read.status, StatusCode::OK, "{}", read.body);
        if read.body["status"] != "drafting" {
            return read.body;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("the proposal was still drafting");
}

async fn audit(db: &PgPool, action: &str) -> Vec<Value> {
    sqlx::query_scalar("SELECT details FROM audit_events WHERE action = $1 ORDER BY id")
        .bind(action)
        .fetch_all(db)
        .await
        .unwrap()
}

/// Reads the reading until it is no longer reading.
async fn read(app: &TestApp, p: &str, id: &str, session: &str) -> Value {
    for _ in 0..400 {
        let got = call(
            app,
            "GET",
            &format!("/projects/{p}/readings/{id}"),
            None,
            session,
        )
        .await;
        assert_eq!(got.status, StatusCode::OK, "{}", got.body);
        if got.body["status"] != "reading" {
            return got.body;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("the documents were still being read");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn an_editor_reads_the_documents_confirms_the_data_and_drafts_with_them(db: PgPool) {
    let (app, sent) = assisted(db.clone()).await;
    let (eddie, vera, p, document) = project(&app).await;

    // Viewers follow readings but do not start them.
    let refused = call(
        &app,
        "POST",
        &format!("/projects/{p}/readings"),
        Some(json!({ "documents": [document] })),
        &vera,
    )
    .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.body);

    let started = call(
        &app,
        "POST",
        &format!("/projects/{p}/readings"),
        Some(json!({ "documents": [document] })),
        &eddie,
    )
    .await;
    assert_eq!(started.status, StatusCode::ACCEPTED, "{}", started.body);
    let id = started.body["id"].as_str().unwrap().to_owned();
    assert!(started.body["sectionsTotal"].as_i64().unwrap() > 1);

    // Asking for a proposal with a reading not confirmed yet is refused.
    let early = read(&app, &p, &id, &vera).await;
    assert_eq!(early["status"], "ready", "{early}");
    let sections = early["sections"].as_array().unwrap();
    assert_eq!(early["sectionsRead"], early["sectionsTotal"]);
    assert!(early["calls"].as_i64().unwrap() >= 1);
    assert!(early["inputTokens"].as_i64().unwrap() >= 500);
    let with_rules: Vec<&Value> = sections
        .iter()
        .filter(|s| !s["rules"].as_array().unwrap().is_empty())
        .collect();
    assert!(!with_rules.is_empty());
    assert_eq!(with_rules[0]["rules"][0]["action"], "decline");
    assert_eq!(early["data"][0]["name"], "applicant.age");
    assert_eq!(early["data"][0]["type"], "integer");
    let not_yet = call(
        &app,
        "POST",
        &format!("/projects/{p}/proposals"),
        Some(json!({ "request": REQUEST, "decisionKey": "credit/salary-loan", "readingId": id })),
        &eddie,
    )
    .await;
    assert_eq!(not_yet.status, StatusCode::CONFLICT, "{}", not_yet.body);
    assert_eq!(not_yet.body["code"], "READING_NOT_READY");

    // The editor corrects the data and confirms them.
    let bad = call(
        &app,
        "PUT",
        &format!("/projects/{p}/readings/{id}/fields"),
        Some(json!({ "fields": [{ "name": "applicant age", "type": "integer" }] })),
        &eddie,
    )
    .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{}", bad.body);
    let by_viewer = call(
        &app,
        "PUT",
        &format!("/projects/{p}/readings/{id}/fields"),
        Some(json!({ "fields": [{ "name": "applicant.age", "type": "integer" }] })),
        &vera,
    )
    .await;
    assert_eq!(
        by_viewer.status,
        StatusCode::FORBIDDEN,
        "{}",
        by_viewer.body
    );
    let fields = json!([
        { "name": "applicant.age", "type": "integer", "unit": "years", "description": "Age" },
        { "name": "applicant.monthlyIncome", "type": "number", "unit": "GNF", "description": "Net monthly income" },
        { "name": "applicant.employment", "type": "string", "values": ["salaried", "civil servant"], "description": "Employment" },
        { "name": "loan.amount", "type": "number", "description": "Amount" },
        { "name": "loan.months", "type": "integer", "description": "Months" }
    ]);
    let confirmed = call(
        &app,
        "PUT",
        &format!("/projects/{p}/readings/{id}/fields"),
        Some(json!({ "fields": fields })),
        &eddie,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.body);
    assert_eq!(confirmed.body["status"], "confirmed");
    assert_eq!(confirmed.body["confirmedBy"]["email"], EDDIE);
    let contract = &confirmed.body["contract"];
    assert_eq!(
        contract["properties"]["applicant"]["properties"]["age"]["type"],
        "integer"
    );
    assert_eq!(
        contract["properties"]["applicant"]["properties"]["employment"]["enum"],
        json!(["salaried", "civil servant"])
    );

    // A proposal asked with the reading is drafted with the agreed contract and the rules found,
    // from the reading's documents.
    let asked = call(
        &app,
        "POST",
        &format!("/projects/{p}/proposals"),
        Some(json!({ "request": REQUEST, "decisionKey": "credit/salary-loan", "readingId": id })),
        &eddie,
    )
    .await;
    assert_eq!(asked.status, StatusCode::ACCEPTED, "{}", asked.body);
    let proposal = asked.body["id"].as_str().unwrap().to_owned();
    let finished = drafted(&app, &p, &proposal, &eddie).await;
    assert_ne!(finished["status"], "drafting");
    let prompts: Vec<String> = sent
        .lock()
        .unwrap()
        .iter()
        .filter(|b| b["response_format"]["json_schema"]["name"] == "proposal")
        .map(|b| b["messages"][1]["content"].as_str().unwrap().to_owned())
        .collect();
    assert!(!prompts.is_empty());
    assert!(
        prompts[0].contains("The input contract an editor agreed"),
        "{}",
        prompts[0]
    );
    assert!(prompts[0].contains("monthlyIncome"));
    assert!(prompts[0].contains("When the applicant is under 21: decline"));

    // Both steps are audited, the reading with the documents that left for the model.
    let requested = audit(&db, "authoring_reading.requested").await;
    assert_eq!(requested.len(), 1);
    assert_eq!(requested[0]["documents"][0]["name"], "policy.md");
    let agreed = audit(&db, "authoring_reading.confirmed").await;
    assert_eq!(agreed[0]["fields"][0], "applicant.age");
    let drafted = audit(&db, "authoring_proposal.requested").await;
    assert_eq!(drafted[0]["readingId"], id.as_str());

    let listed = call(&app, "GET", &format!("/projects/{p}/readings"), None, &vera).await;
    assert_eq!(listed.status, StatusCode::OK);
    assert_eq!(listed.body[0]["id"], id.as_str());
    assert!(listed.body[0]["sections"].is_null());
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn readings_need_a_language_model(db: PgPool) {
    let app = with_database(db.clone());
    let admin = signed_in_admin(&app).await;
    let p = call(
        &app,
        "POST",
        "/projects",
        Some(json!({ "key": "credit", "name": "Credit" })),
        &admin,
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let off = call(
        &app,
        "POST",
        &format!("/projects/{p}/readings"),
        Some(json!({ "documents": [uuid::Uuid::new_v4()] })),
        &admin,
    )
    .await;
    assert_eq!(off.status, StatusCode::FORBIDDEN, "{}", off.body);
    assert_eq!(off.body["code"], "MODULE_OFF");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn an_unknown_reading_is_not_found_and_a_reading_needs_a_document(db: PgPool) {
    let (app, _) = assisted(db).await;
    let (eddie, _, p, _) = project(&app).await;
    let missing = call(
        &app,
        "GET",
        &format!("/projects/{p}/readings/{}", uuid::Uuid::new_v4()),
        None,
        &eddie,
    )
    .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(missing.body["code"], "READING_NOT_FOUND");
    let none = call(
        &app,
        "POST",
        &format!("/projects/{p}/readings"),
        Some(json!({ "documents": [] })),
        &eddie,
    )
    .await;
    assert_eq!(none.status, StatusCode::BAD_REQUEST, "{}", none.body);
}

/// Reads the reading until its plan is no longer drafting.
async fn planned(app: &TestApp, p: &str, id: &str, session: &str) -> Value {
    for _ in 0..400 {
        let got = call(
            app,
            "GET",
            &format!("/projects/{p}/readings/{id}"),
            None,
            session,
        )
        .await;
        assert_eq!(got.status, StatusCode::OK, "{}", got.body);
        if got.body["plan"]["status"] != "drafting" {
            return got.body;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("the plan was still drafting");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_confirmed_reading_is_grouped_into_decisions_each_drafted_into_a_proposal(db: PgPool) {
    let (app, sent) = assisted(db.clone()).await;
    let (eddie, vera, p, document) = project(&app).await;
    let started = call(
        &app,
        "POST",
        &format!("/projects/{p}/readings"),
        Some(json!({ "documents": [document] })),
        &eddie,
    )
    .await;
    let id = started.body["id"].as_str().unwrap().to_owned();
    let ready = read(&app, &p, &id, &eddie).await;
    let plan_path = format!("/projects/{p}/readings/{id}/plan");
    let ask = json!({ "request": REQUEST, "decisionKey": "credit/salary-loan" });

    // Only a confirmed reading is planned, by an editor, with a decision key.
    let early = call(&app, "POST", &plan_path, Some(ask.clone()), &eddie).await;
    assert_eq!(early.status, StatusCode::CONFLICT, "{}", early.body);
    assert_eq!(early.body["code"], "READING_NOT_READY");
    let fields: Vec<Value> = ready["data"].as_array().unwrap().clone();
    let confirmed = call(
        &app,
        "PUT",
        &format!("/projects/{p}/readings/{id}/fields"),
        Some(json!({ "fields": fields })),
        &eddie,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.body);
    assert!(confirmed.body["plan"].is_null());
    let by_viewer = call(&app, "POST", &plan_path, Some(ask.clone()), &vera).await;
    assert_eq!(
        by_viewer.status,
        StatusCode::FORBIDDEN,
        "{}",
        by_viewer.body
    );
    let bad_key = call(
        &app,
        "POST",
        &plan_path,
        Some(json!({ "request": REQUEST, "decisionKey": "Not a key" })),
        &eddie,
    )
    .await;
    assert_eq!(bad_key.status, StatusCode::BAD_REQUEST, "{}", bad_key.body);

    let asked = call(&app, "POST", &plan_path, Some(ask), &eddie).await;
    assert_eq!(asked.status, StatusCode::ACCEPTED, "{}", asked.body);
    assert_eq!(asked.body["plan"]["drafts"], 1);
    assert_eq!(asked.body["plan"]["requestedBy"]["email"], EDDIE);
    let done = planned(&app, &p, &id, &vera).await;
    let plan = &done["plan"];
    assert_eq!(plan["status"], "ready", "{plan}");
    assert_eq!(plan["decisionsTotal"], 2);
    assert_eq!(plan["decisionsDrafted"], 2);
    assert!(plan["inputTokens"].as_i64().unwrap() > 0);

    // Two decisions, each drafted from its own rules into a proposal on the reading.
    let decisions = plan["decisions"].as_array().unwrap();
    let keys: Vec<&str> = decisions
        .iter()
        .map(|d| d["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        ["credit/salary-loan-eligibility", "credit/salary-loan-term"]
    );
    assert_eq!(decisions[0]["rules"], json!([0, 1]));
    assert_eq!(decisions[0]["scores"].as_array().unwrap().len(), 1);
    for decision in decisions {
        let proposal = decision["proposalId"].as_str().unwrap();
        let got = drafted(&app, &p, proposal, &vera).await;
        assert_eq!(got["status"], "ready", "{got}");
        assert_eq!(got["decisionKey"], decision["key"]);
    }
    let prompts: Vec<String> = sent
        .lock()
        .unwrap()
        .iter()
        .filter(|b| b["response_format"]["json_schema"]["name"] == "proposal")
        .map(|b| b["messages"][1]["content"].as_str().unwrap().to_owned())
        .collect();
    // Each decision is asked alone, for scenarios at its rules' boundaries (the recorded
    // proposal cites sections a decision was not given, so each is corrected up to 3 times).
    assert!(
        prompts[0].contains("This decision: Eligibility."),
        "{}",
        prompts[0]
    );
    assert!(prompts[0].contains("boundaries"));
    assert!(prompts.iter().any(|p| p.contains("This decision: Term.")));
    assert!(!prompts
        .iter()
        .any(|p| p.contains("Eligibility.") && p.contains("Term.")));

    // The conflicts and gaps between documents, and the coverage of the sections.
    assert_eq!(plan["conflicts"][0]["rules"], json!([0, 1]));
    assert_eq!(plan["gaps"].as_array().unwrap().len(), 1);
    let coverage = &plan["coverage"];
    assert!(coverage["withRules"].as_u64().unwrap() >= 3);
    let sections = coverage["sections"].as_array().unwrap();
    let first_rule = sections
        .iter()
        .flat_map(|s| s["rules"].as_array().unwrap())
        .next()
        .unwrap();
    assert_eq!(first_rule["decision"], "credit/salary-loan-eligibility");
    let kinds: Vec<&str> = coverage["questions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| q["kind"].as_str().unwrap())
        .collect();
    assert!(
        kinds.contains(&"conflict") && kinds.contains(&"gap") && kinds.contains(&"question"),
        "{kinds:?}"
    );

    // Audited with the documents that left for the model; the list shows the plan's state only.
    let planned_events = audit(&db, "authoring_reading.planned").await;
    assert_eq!(planned_events.len(), 1);
    assert_eq!(planned_events[0]["decisionKey"], "credit/salary-loan");
    assert_eq!(planned_events[0]["documents"][0]["name"], "policy.md");
    let listed = call(&app, "GET", &format!("/projects/{p}/readings"), None, &vera).await;
    assert_eq!(listed.body[0]["plan"]["status"], "ready");
    assert!(listed.body[0]["plan"]["decisions"].is_null());
}
