#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

//! Proposals from the authoring assistant (DNK-111): drafted from the library, checked, then
//! accepted in whole or in part, or discarded. The model is a fake OpenAI-compatible endpoint (as
//! Ollama serves) answering recorded proposals.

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
const WRONG_AGE: &str =
    include_str!("../../../crates/authoring/tests/recorded/credit-wrong-age.json");
const BROKEN: &str = include_str!("../../../crates/authoring/tests/recorded/credit-broken.json");
const REQUEST: &str = "Create the salary loan eligibility decision from the policy.";

/// A fake model: answers each request with the next of `answers` (the last one again once they
/// run out), or with an error status; records what it is sent.
#[derive(Clone)]
struct Model {
    sent: Arc<Mutex<Vec<Value>>>,
    answers: Arc<Mutex<Vec<String>>>,
    failing: Arc<Mutex<bool>>,
}

impl Model {
    async fn start(answers: &[&str]) -> (Self, String) {
        use axum::routing::post;
        let model = Model {
            sent: Default::default(),
            answers: Arc::new(Mutex::new(
                answers.iter().map(|a| (*a).to_owned()).collect(),
            )),
            failing: Default::default(),
        };
        let app = axum::Router::new()
            .route(
                "/v1/messages",
                post(
                    |axum::extract::State(model): axum::extract::State<Model>,
                     axum::Json(body): axum::Json<Value>| async move {
                        let index = {
                            let mut sent = model.sent.lock().unwrap();
                            sent.push(body);
                            sent.len() - 1
                        };
                        let answers = model.answers.lock().unwrap();
                        let text = &answers[index.min(answers.len() - 1)];
                        axum::Json(json!({
                            "model": "claude-x",
                            "stop_reason": "end_turn",
                            "content": [{ "type": "text", "text": text }],
                            "usage": { "input_tokens": 700, "output_tokens": 200 }
                        }))
                    },
                ),
            )
            .route(
                "/v1/chat/completions",
                post(
                    |axum::extract::State(model): axum::extract::State<Model>,
                     axum::Json(body): axum::Json<Value>| async move {
                        let index = {
                            let mut sent = model.sent.lock().unwrap();
                            sent.push(body);
                            sent.len() - 1
                        };
                        if *model.failing.lock().unwrap() {
                            return (
                                StatusCode::INTERNAL_SERVER_ERROR,
                                axum::Json(json!({ "error": "down" })),
                            );
                        }
                        let answers = model.answers.lock().unwrap();
                        let text = &answers[index.min(answers.len() - 1)];
                        (
                            StatusCode::OK,
                            axum::Json(json!({
                                "model": "qwen3:8b",
                                "choices": [{ "index": 0, "finish_reason": "stop",
                                    "message": { "role": "assistant", "content": text } }],
                                "usage": { "prompt_tokens": 900, "completion_tokens": 300 }
                            })),
                        )
                    },
                ),
            )
            .with_state(model.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!(
            "http://{}/v1/chat/completions",
            listener.local_addr().unwrap()
        );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (model, url)
    }

    fn prompt(&self, index: usize) -> String {
        self.sent.lock().unwrap()[index]["messages"][1]["content"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    fn calls(&self) -> usize {
        self.sent.lock().unwrap().len()
    }
}

async fn assisted(db: PgPool, answers: &[&str]) -> (TestApp, Model) {
    let (model, url) = Model::start(answers).await;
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
    (app, model)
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

async fn ask(app: &TestApp, p: &str, document: &str, key: &str, session: &str) -> Reply {
    call(
        app,
        "POST",
        &format!("/projects/{p}/proposals"),
        Some(json!({ "request": REQUEST, "decisionKey": key, "documents": [document] })),
        session,
    )
    .await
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

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_new_decision_is_proposed_from_the_documents_with_sources_questions_and_checks(
    db: PgPool,
) {
    let (app, model) = assisted(db.clone(), &[GOOD]).await;
    let (eddie, vera, p, document) = project(&app).await;

    let asked = ask(&app, &p, &document, "credit/salary-loan", &eddie).await;
    assert_eq!(asked.status, StatusCode::ACCEPTED, "{}", asked.body);
    assert_eq!(asked.body["status"], "drafting");
    assert_eq!(asked.body["request"], REQUEST);
    assert_eq!(asked.body["decisionId"], Value::Null);
    let id = asked.body["id"].as_str().unwrap().to_owned();

    // A viewer reads it too.
    let proposal = drafted(&app, &p, &id, &vera).await;
    assert_eq!(proposal["status"], "ready", "{proposal}");
    assert_eq!(proposal["passed"], true);
    assert_eq!(proposal["attempts"], 1);
    assert_eq!(proposal["model"], "qwen3:8b");
    assert_eq!(proposal["inputTokens"], 900);
    assert_eq!(proposal["documents"][0]["name"], "policy.md");
    assert_eq!(proposal["documents"][0]["version"], 1);
    let body = &proposal["proposal"];
    assert_eq!(body["passedFirst"], true);
    assert_eq!(body["checks"]["graph"], Value::Null);
    assert_eq!(body["checks"]["scenarios"].as_array().unwrap().len(), 2);
    assert!(body["graph"]["nodes"].is_array());
    // Each change cites its sections, with their headings; one cites none: an assumption.
    let changes = body["changes"].as_array().unwrap();
    let eligibility = changes
        .iter()
        .find(|c| c["sources"][0]["reference"] == "policy.md#4")
        .unwrap();
    assert_eq!(eligibility["sources"][0]["heading"], "Eligibility");
    assert_eq!(eligibility["assumption"], false);
    let assumed: Vec<_> = changes.iter().filter(|c| c["assumption"] == true).collect();
    assert_eq!(assumed.len(), 1);
    assert_eq!(assumed[0]["description"], "Labels in English and French");
    assert_eq!(body["questions"].as_array().unwrap().len(), 2);

    // The model read each section under its reference, and nothing reached a decision yet.
    assert!(model.prompt(0).contains("[policy.md#4] Eligibility"));
    let decisions = call(
        &app,
        "GET",
        &format!("/projects/{p}/decisions"),
        None,
        &eddie,
    )
    .await;
    assert_eq!(decisions.body["items"].as_array().unwrap().len(), 0);

    // The request is audited with the document versions sent to the model.
    let requested = audit(&db, "authoring_proposal.requested").await;
    assert_eq!(requested.len(), 1);
    assert_eq!(requested[0]["documents"][0]["name"], "policy.md");
    assert_eq!(requested[0]["model"], "qwen3:8b");

    // The request and the proposal are sealed: no policy text in clear.
    let payload: Vec<u8> = sqlx::query_scalar("SELECT payload FROM authoring_proposals")
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&payload).contains("salary loan"));

    let listed = call(
        &app,
        "GET",
        &format!("/projects/{p}/proposals?decisionKey=credit/salary-loan"),
        None,
        &vera,
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.body);
    assert_eq!(listed.body.as_array().unwrap().len(), 1);
    assert_eq!(listed.body[0]["requestedBy"]["email"], EDDIE);
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn accepting_creates_the_decision_with_the_chosen_scenarios_and_is_audited(db: PgPool) {
    let (app, _) = assisted(db.clone(), &[GOOD]).await;
    let (eddie, vera, p, document) = project(&app).await;
    let id = ask(&app, &p, &document, "credit/salary-loan", &eddie)
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let proposal = drafted(&app, &p, &id, &eddie).await;
    let accept = format!("/projects/{p}/proposals/{id}/accept");

    let refused = call(&app, "POST", &accept, Some(json!({ "graph": true })), &vera).await;
    assert_error(&refused, StatusCode::FORBIDDEN, "FORBIDDEN");
    let nothing = call(&app, "POST", &accept, Some(json!({})), &eddie).await;
    assert_error(&nothing, StatusCode::BAD_REQUEST, "INVALID_REQUEST");
    let unknown = call(
        &app,
        "POST",
        &accept,
        Some(json!({ "graph": true, "scenarios": [9] })),
        &eddie,
    )
    .await;
    assert_error(&unknown, StatusCode::BAD_REQUEST, "INVALID_REQUEST");
    // A new decision's scenarios need its graph.
    let alone = call(
        &app,
        "POST",
        &accept,
        Some(json!({ "scenarios": [0] })),
        &eddie,
    )
    .await;
    assert_error(&alone, StatusCode::BAD_REQUEST, "INVALID_REQUEST");

    let accepted = call(
        &app,
        "POST",
        &accept,
        Some(json!({ "graph": true, "scenarios": [1] })),
        &eddie,
    )
    .await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.body);
    assert_eq!(accepted.body["status"], "accepted");
    assert_eq!(
        accepted.body["taken"],
        json!({ "graph": true, "scenarios": [1] })
    );
    assert_eq!(accepted.body["decidedBy"]["email"], EDDIE);
    let decision = accepted.body["decisionId"].as_str().unwrap().to_owned();

    let draft = call(
        &app,
        "GET",
        &format!("/projects/{p}/decisions/{decision}"),
        None,
        &eddie,
    )
    .await;
    assert_eq!(draft.body["key"], "credit/salary-loan");
    assert_eq!(draft.body["content"], proposal["proposal"]["graph"]);
    let scenarios = call(
        &app,
        "GET",
        &format!("/projects/{p}/test-scenarios?decisionId={decision}"),
        None,
        &eddie,
    )
    .await;
    let names: Vec<&str> = scenarios.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [proposal["proposal"]["scenarios"][1]["name"]
            .as_str()
            .unwrap()]
    );
    assert_eq!(scenarios.body["items"][0]["match"], "partial");

    // The edit is the editor's, with the proposal, its sources and checks in the audit log.
    let audited = audit(&db, "authoring_proposal.accepted").await;
    assert_eq!(audited.len(), 1);
    assert_eq!(audited[0]["proposalId"], id.as_str());
    assert_eq!(audited[0]["decisionId"], decision.as_str());
    assert_eq!(audited[0]["graph"], true);
    assert!(audited[0]["sources"]
        .as_array()
        .unwrap()
        .contains(&json!("policy.md#4")));
    assert_eq!(
        audited[0]["assumptions"],
        json!(["Labels in English and French"])
    );
    assert_eq!(audited[0]["checksPassed"], true);
    assert_eq!(audit(&db, "decision.created").await.len(), 1);

    // Decided once.
    let again = call(
        &app,
        "POST",
        &accept,
        Some(json!({ "graph": true })),
        &eddie,
    )
    .await;
    assert_error(&again, StatusCode::CONFLICT, "PROPOSAL_NOT_READY");
    assert_eq!(again.body["details"]["status"], "accepted");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_change_is_drafted_from_the_current_graph_corrected_then_saved_at_the_seen_revision(
    db: PgPool,
) {
    let (app, model) = assisted(db.clone(), &[WRONG_AGE, GOOD]).await;
    let (eddie, _, p, document) = project(&app).await;
    let created = call(
        &app,
        "POST",
        &format!("/projects/{p}/decisions"),
        Some(json!({ "key": "credit/salary-loan" })),
        &eddie,
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let decision = created.body["id"].as_str().unwrap().to_owned();
    let revision = created.body["revision"].as_i64().unwrap();

    let asked = ask(&app, &p, &document, "credit/salary-loan", &eddie).await;
    assert_eq!(asked.body["decisionId"], decision.as_str());
    let id = asked.body["id"].as_str().unwrap().to_owned();
    let proposal = drafted(&app, &p, &id, &eddie).await;
    assert_eq!(proposal["status"], "ready", "{proposal}");
    assert_eq!(proposal["attempts"], 2);
    assert_eq!(proposal["passed"], true);
    assert_eq!(proposal["proposal"]["passedFirst"], false);
    assert_eq!(proposal["inputTokens"], 1800);
    // The model saw the graph to change, then the failures of its first answer.
    assert!(model.prompt(0).contains("The current graph, to change"));
    assert!(model
        .prompt(1)
        .contains("policy.md#99 is not a section you were given"));

    let accept = format!("/projects/{p}/proposals/{id}/accept");
    let no_revision = call(
        &app,
        "POST",
        &accept,
        Some(json!({ "graph": true })),
        &eddie,
    )
    .await;
    assert_error(&no_revision, StatusCode::BAD_REQUEST, "INVALID_REQUEST");
    let stale = call(
        &app,
        "POST",
        &accept,
        Some(json!({ "graph": true, "revision": revision - 1 })),
        &eddie,
    )
    .await;
    assert_error(&stale, StatusCode::CONFLICT, "DECISION_CONFLICT");
    let saved = call(
        &app,
        "POST",
        &accept,
        Some(json!({ "graph": true, "scenarios": [0, 1], "revision": revision })),
        &eddie,
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let draft = call(
        &app,
        "GET",
        &format!("/projects/{p}/decisions/{decision}"),
        None,
        &eddie,
    )
    .await;
    assert_eq!(draft.body["revision"], revision + 1);
    assert_eq!(draft.body["content"], proposal["proposal"]["graph"]);
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn what_still_fails_is_shown_failed_and_can_be_discarded(db: PgPool) {
    let (app, _) = assisted(db.clone(), &[BROKEN]).await;
    let (eddie, vera, p, document) = project(&app).await;
    let id = ask(&app, &p, &document, "credit/salary-loan", &eddie)
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let proposal = drafted(&app, &p, &id, &eddie).await;
    assert_eq!(proposal["status"], "ready");
    assert_eq!(proposal["passed"], false);
    assert_eq!(proposal["attempts"], 3);
    assert!(proposal["proposal"]["checks"]["graph"]
        .as_str()
        .unwrap()
        .contains("outputNode"));

    let discard = format!("/projects/{p}/proposals/{id}/discard");
    let refused = call(&app, "POST", &discard, None, &vera).await;
    assert_error(&refused, StatusCode::FORBIDDEN, "FORBIDDEN");
    let discarded = call(&app, "POST", &discard, None, &eddie).await;
    assert_eq!(discarded.status, StatusCode::OK, "{}", discarded.body);
    assert_eq!(discarded.body["status"], "discarded");
    assert_eq!(audit(&db, "authoring_proposal.discarded").await.len(), 1);
    let decisions = call(
        &app,
        "GET",
        &format!("/projects/{p}/decisions"),
        None,
        &eddie,
    )
    .await;
    assert_eq!(decisions.body["items"].as_array().unwrap().len(), 0);
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_model_that_does_not_answer_leaves_a_failed_proposal(db: PgPool) {
    let (app, model) = assisted(db.clone(), &[GOOD]).await;
    *model.failing.lock().unwrap() = true;
    let (eddie, _, p, document) = project(&app).await;
    let id = ask(&app, &p, &document, "credit/salary-loan", &eddie)
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let proposal = drafted(&app, &p, &id, &eddie).await;
    assert_eq!(proposal["status"], "failed");
    assert!(proposal["error"].as_str().is_some_and(|e| !e.is_empty()));
    assert_eq!(proposal["proposal"], Value::Null);
    let accept = call(
        &app,
        "POST",
        &format!("/projects/{p}/proposals/{id}/accept"),
        Some(json!({ "graph": true })),
        &eddie,
    )
    .await;
    assert_error(&accept, StatusCode::CONFLICT, "PROPOSAL_NOT_READY");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn only_editors_ask_and_only_with_documents_of_the_library(db: PgPool) {
    let (app, model) = assisted(db.clone(), &[GOOD]).await;
    let (eddie, vera, p, document) = project(&app).await;
    let viewer = ask(&app, &p, &document, "credit/salary-loan", &vera).await;
    assert_error(&viewer, StatusCode::FORBIDDEN, "FORBIDDEN");
    let missing = ask(
        &app,
        &p,
        &uuid::Uuid::new_v4().to_string(),
        "credit/salary-loan",
        &eddie,
    )
    .await;
    assert_error(&missing, StatusCode::NOT_FOUND, "DOCUMENT_NOT_FOUND");
    let bad_key = ask(&app, &p, &document, "Credit Loan", &eddie).await;
    assert_eq!(bad_key.status, StatusCode::BAD_REQUEST, "{}", bad_key.body);
    let none = call(
        &app,
        "POST",
        &format!("/projects/{p}/proposals"),
        Some(json!({ "request": REQUEST, "decisionKey": "credit/x", "documents": [] })),
        &eddie,
    )
    .await;
    assert_error(&none, StatusCode::BAD_REQUEST, "INVALID_REQUEST");
    let empty = call(
        &app,
        "POST",
        &format!("/projects/{p}/proposals"),
        Some(json!({ "request": "  ", "decisionKey": "credit/x", "documents": [document] })),
        &eddie,
    )
    .await;
    assert_error(&empty, StatusCode::BAD_REQUEST, "INVALID_REQUEST");
    assert_eq!(model.calls(), 0);
    assert_eq!(audit(&db, "authoring_proposal.requested").await.len(), 0);
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn proposals_need_a_language_model(db: PgPool) {
    let app = build(db, Arc::new(donka_engine::ZenRuntime::new(1)), BASE);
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
    let refused = call(
        &app,
        "GET",
        &format!("/projects/{p}/proposals"),
        None,
        &admin,
    )
    .await;
    assert_error(&refused, StatusCode::FORBIDDEN, "MODULE_OFF");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_paid_messages_api_drafts_the_same_proposal(db: PgPool) {
    let (_, url) = Model::start(&[GOOD]).await;
    let app = with_explainer(
        db,
        donka_explain::Settings {
            url: url.replace("/v1/chat/completions", "/v1/messages"),
            api_key: "sk-test".into(),
            protocol: donka_explain::Protocol::Anthropic,
            model: "claude-x".into(),
            timeout: std::time::Duration::from_secs(10),
            fallbacks: false,
        },
    );
    let (eddie, _, p, document) = project(&app).await;
    let id = ask(&app, &p, &document, "credit/salary-loan", &eddie)
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let proposal = drafted(&app, &p, &id, &eddie).await;
    assert_eq!(proposal["status"], "ready", "{proposal}");
    assert_eq!(proposal["passed"], true);
    assert_eq!(proposal["model"], "claude-x");
    assert_eq!(proposal["inputTokens"], 700);
}
