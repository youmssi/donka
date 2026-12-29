#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

//! The conversation about a decision (DNK-112): members ask, the assistant answers with sources
//! it was given, and a change asked becomes a checked proposal (DNK-111), never an edit. The model
//! is a fake OpenAI-compatible endpoint (as Ollama serves).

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
const KEY: &str = "credit/salary-loan";
const ANSWER: &str = r#"{"kind":"answer","text":"Applicants must be 21 to 65.","sources":["policy.md#4","policy.md#99","node:Nowhere"]}"#;
const CHANGE: &str = r#"{"kind":"change","text":"I will propose the salary loan decision from the policy.","sources":["policy.md#4"],"change":"Create the salary loan eligibility decision from the policy."}"#;

/// A fake model: answers each request with the next of `answers` (the last one again once they
/// run out), or with an error status; records what it is sent.
#[derive(Clone)]
struct Model {
    sent: Arc<Mutex<Vec<Value>>>,
    answers: Arc<Mutex<Vec<String>>>,
    failing: Arc<Mutex<bool>>,
    /// Thinking streamed apart before the answer, as Ollama sends a reasoning model's.
    thinking: Arc<Mutex<Option<String>>>,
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
            thinking: Default::default(),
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
                            return axum::response::IntoResponse::into_response((
                                StatusCode::INTERNAL_SERVER_ERROR,
                                axum::Json(json!({ "error": "down" })),
                            ));
                        }
                        let answers = model.answers.lock().unwrap();
                        let text = &answers[index.min(answers.len() - 1)];
                        let streamed = model.sent.lock().unwrap()[index]["stream"] == json!(true);
                        if streamed {
                            // As Ollama streams: a chunk of a few characters per event.
                            let mut events = String::new();
                            if let Some(thinking) = model.thinking.lock().unwrap().as_deref() {
                                let chars: Vec<char> = thinking.chars().collect();
                                for piece in chars.chunks(5) {
                                    let piece: String = piece.iter().collect();
                                    events.push_str(&format!(
                                        "data: {}\n\n",
                                        json!({ "model": "qwen3:8b", "choices": [{ "index": 0,
                                            "delta": { "content": "", "reasoning": piece } }] })
                                    ));
                                }
                            }
                            let chars: Vec<char> = text.chars().collect();
                            for piece in chars.chunks(7) {
                                let piece: String = piece.iter().collect();
                                events.push_str(&format!(
                                    "data: {}\n\n",
                                    json!({ "model": "qwen3:8b", "choices": [{ "index": 0,
                                        "delta": { "content": piece } }] })
                                ));
                            }
                            events.push_str(&format!(
                                "data: {}\n\ndata: [DONE]\n\n",
                                json!({ "model": "qwen3:8b", "choices": [{ "index": 0,
                                    "delta": {}, "finish_reason": "stop" }],
                                    "usage": { "prompt_tokens": 900, "completion_tokens": 300 } })
                            ));
                            return axum::response::IntoResponse::into_response((
                                StatusCode::OK,
                                [(header::CONTENT_TYPE, "text/event-stream")],
                                events,
                            ));
                        }
                        axum::response::IntoResponse::into_response((
                            StatusCode::OK,
                            axum::Json(json!({
                                "model": "qwen3:8b",
                                "choices": [{ "index": 0, "finish_reason": "stop",
                                    "message": { "role": "assistant", "content": text } }],
                                "usage": { "prompt_tokens": 900, "completion_tokens": 300 }
                            })),
                        ))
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

async fn ask(app: &TestApp, p: &str, question: &str, documents: &[&str], session: &str) -> Reply {
    call(
        app,
        "POST",
        &format!("/projects/{p}/conversation"),
        Some(json!({ "decisionKey": KEY, "question": question, "documents": documents })),
        session,
    )
    .await
}

async fn conversation(app: &TestApp, p: &str, session: &str) -> Reply {
    call(
        app,
        "GET",
        &format!("/projects/{p}/conversation?decisionKey={KEY}"),
        None,
        session,
    )
    .await
}

async fn audit(db: &PgPool, action: &str) -> Vec<Value> {
    sqlx::query_scalar("SELECT details FROM audit_events WHERE action = $1 ORDER BY id")
        .bind(action)
        .fetch_all(db)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_member_asks_and_reads_answers_with_the_sources_given(db: PgPool) {
    let (app, model) = assisted(db.clone(), &[ANSWER]).await;
    let (eddie, vera, p, document) = project(&app).await;

    let asked = ask(&app, &p, "Who is eligible?", &[&document], &vera).await;
    assert_eq!(asked.status, StatusCode::OK, "{}", asked.body);
    let question = &asked.body["question"];
    assert_eq!(question["role"], "person");
    assert_eq!(question["text"], "Who is eligible?");
    assert_eq!(question["author"]["email"], VERA);
    assert_eq!(question["documents"][0]["name"], "policy.md");
    let answer = &asked.body["answer"];
    assert_eq!(answer["role"], "assistant");
    assert_eq!(answer["author"], Value::Null);
    assert_eq!(answer["text"], "Applicants must be 21 to 65.");
    // Only the sources it was given are kept, with their headings.
    assert_eq!(
        answer["sources"],
        json!([{ "reference": "policy.md#4", "heading": "Eligibility" }])
    );
    assert_eq!(asked.body["changeNotStarted"], Value::Null);
    // The model read the section under its reference; the decision does not exist yet.
    assert!(model.prompt(0).contains("[policy.md#4] Eligibility"));
    assert!(model.prompt(0).contains("The decision does not exist yet."));

    // A follow-up carries the conversation so far, and every member reads it.
    let again = ask(&app, &p, "And the maximum amount?", &[], &eddie).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    let prompt = model.prompt(1);
    assert!(
        prompt.contains("Person: Who is eligible?\nAssistant: Applicants must be 21 to 65."),
        "{prompt}"
    );
    let read = conversation(&app, &p, &eddie).await;
    assert_eq!(read.status, StatusCode::OK, "{}", read.body);
    let messages = read.body.as_array().unwrap();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[0]["author"]["email"], VERA);
    assert_eq!(messages[1]["sources"][0]["heading"], "Eligibility");
    assert_eq!(messages[2]["author"]["email"], EDDIE);

    // Each question is audited with the documents sent; the messages are sealed.
    let asked = audit(&db, "authoring_conversation.asked").await;
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0]["documents"][0]["name"], "policy.md");
    assert_eq!(asked[0]["model"], "qwen3:8b");
    let payloads: Vec<Vec<u8>> = sqlx::query_scalar("SELECT payload FROM authoring_messages")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(payloads.len(), 4);
    assert!(payloads
        .iter()
        .all(|p| !String::from_utf8_lossy(p).contains("eligible")));
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_change_asked_by_an_editor_becomes_a_checked_proposal(db: PgPool) {
    let (app, _) = assisted(db.clone(), &[CHANGE, GOOD]).await;
    let (eddie, _, p, document) = project(&app).await;

    let asked = ask(
        &app,
        &p,
        "Build the decision from the policy",
        &[&document],
        &eddie,
    )
    .await;
    assert_eq!(asked.status, StatusCode::OK, "{}", asked.body);
    let id = asked.body["answer"]["proposalId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(asked.body["changeNotStarted"], Value::Null);
    for _ in 0..200 {
        let read = call(
            &app,
            "GET",
            &format!("/projects/{p}/proposals/{id}"),
            None,
            &eddie,
        )
        .await;
        assert_eq!(read.status, StatusCode::OK, "{}", read.body);
        if read.body["status"] != "drafting" {
            assert_eq!(read.body["status"], "ready", "{}", read.body);
            assert_eq!(
                read.body["request"],
                "Create the salary loan eligibility decision from the policy."
            );
            // Nothing reached a decision: the proposal waits to be accepted.
            let decisions = call(
                &app,
                "GET",
                &format!("/projects/{p}/decisions"),
                None,
                &eddie,
            )
            .await;
            assert_eq!(decisions.body["items"].as_array().unwrap().len(), 0);
            let read = conversation(&app, &p, &eddie).await;
            assert_eq!(read.body[1]["proposalId"], id.as_str());
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("the proposal was still drafting");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_change_is_not_drafted_for_a_viewer_or_without_documents(db: PgPool) {
    let (app, model) = assisted(db.clone(), &[CHANGE]).await;
    let (eddie, vera, p, document) = project(&app).await;

    let viewer = ask(&app, &p, "Raise the age limit", &[&document], &vera).await;
    assert_eq!(viewer.status, StatusCode::OK, "{}", viewer.body);
    assert_eq!(viewer.body["changeNotStarted"], "viewer");
    assert_eq!(viewer.body["answer"]["proposalId"], Value::Null);

    let bare = ask(&app, &p, "Raise the age limit", &[], &eddie).await;
    assert_eq!(bare.body["changeNotStarted"], "no_documents");
    assert_eq!(bare.body["answer"]["proposalId"], Value::Null);

    assert_eq!(model.calls(), 2);
    assert!(audit(&db, "authoring_proposal.requested").await.is_empty());
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_model_that_does_not_answer_keeps_the_question(db: PgPool) {
    let (app, model) = assisted(db.clone(), &[ANSWER]).await;
    let (eddie, _, p, _) = project(&app).await;
    *model.failing.lock().unwrap() = true;

    let asked = ask(&app, &p, "Who is eligible?", &[], &eddie).await;
    assert_error(&asked, StatusCode::BAD_GATEWAY, "ASSISTANT_UNAVAILABLE");
    let read = conversation(&app, &p, &eddie).await;
    assert_eq!(read.body.as_array().unwrap().len(), 1);
    assert_eq!(read.body[0]["text"], "Who is eligible?");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn questions_are_checked_and_need_a_model(db: PgPool) {
    let (app, model) = assisted(db.clone(), &[ANSWER]).await;
    let (eddie, _, p, _) = project(&app).await;
    let empty = ask(&app, &p, "  ", &[], &eddie).await;
    assert_eq!(empty.status, StatusCode::BAD_REQUEST, "{}", empty.body);
    let long = ask(&app, &p, &"a".repeat(2001), &[], &eddie).await;
    assert_eq!(long.status, StatusCode::BAD_REQUEST, "{}", long.body);
    let unknown = ask(
        &app,
        &p,
        "Who?",
        &["00000000-0000-0000-0000-000000000000"],
        &eddie,
    )
    .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND, "{}", unknown.body);
    assert_eq!(model.calls(), 0);
    assert!(conversation(&app, &p, &eddie)
        .await
        .body
        .as_array()
        .unwrap()
        .is_empty());
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn the_conversation_needs_a_language_model(db: PgPool) {
    let offline = build(db, Arc::new(donka_engine::ZenRuntime::new(1)), BASE);
    let admin = signed_in_admin(&offline).await;
    let p = call(
        &offline,
        "POST",
        "/projects",
        Some(json!({ "key": "other", "name": "Other" })),
        &admin,
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let refused = conversation(&offline, &p, &admin).await;
    assert_error(&refused, StatusCode::FORBIDDEN, "MODULE_OFF");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn conversations_go_with_their_project(db: PgPool) {
    // Projects are archived, and their audit trail keeps them; when a project row is removed (by
    // an operator), its conversations go with it, and a proposal's removal leaves the message.
    let rules: Vec<(String, String)> = sqlx::query_as(
        "SELECT confrelid::regclass::text, confdeltype::text FROM pg_constraint \
         WHERE conrelid = 'authoring_messages'::regclass AND contype = 'f' ORDER BY 1",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert!(
        rules.contains(&("projects".into(), "c".into())),
        "{rules:?}"
    );
    assert!(
        rules.contains(&("authoring_proposals".into(), "n".into())),
        "{rules:?}"
    );
}

/// The UI message stream's parts, each `data:` line read as JSON (`[DONE]` as a string).
fn parts(body: &Value) -> Vec<Value> {
    body.as_str()
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).unwrap_or(Value::String(data.to_owned())))
        .collect()
}

async fn ask_streamed(
    app: &TestApp,
    p: &str,
    question: &str,
    documents: &[&str],
    session: &str,
) -> Reply {
    call(
        app,
        "POST",
        &format!("/projects/{p}/conversation/stream"),
        Some(json!({ "decisionKey": KEY, "question": question, "documents": documents })),
        session,
    )
    .await
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn the_answer_is_written_as_the_model_writes_it_then_kept_as_the_json_route_keeps_it(
    db: PgPool,
) {
    let (app, model) = assisted(db.clone(), &[ANSWER]).await;
    let (_, vera, p, document) = project(&app).await;

    let streamed = ask_streamed(&app, &p, "Who is eligible?", &[&document], &vera).await;
    assert_eq!(streamed.status, StatusCode::OK, "{}", streamed.body);
    assert_eq!(model.sent.lock().unwrap()[0]["stream"], json!(true));
    let parts = parts(&streamed.body);
    let kinds: Vec<&str> = parts
        .iter()
        .map(|p| p["type"].as_str().unwrap_or("[DONE]"))
        .collect();
    assert_eq!(kinds.first(), Some(&"start"));
    assert_eq!(kinds[1], "data-question");
    assert_eq!(parts[1]["data"]["text"], "Who is eligible?");
    assert_eq!(kinds[2], "text-start");
    // The answer's text, and only it, arrives piece by piece.
    let text: String = parts
        .iter()
        .filter(|p| p["type"] == "text-delta")
        .map(|p| p["delta"].as_str().unwrap())
        .collect();
    assert_eq!(text, "Applicants must be 21 to 65.");
    assert!(parts.iter().filter(|p| p["type"] == "text-delta").count() > 1);
    let tail: Vec<&str> = kinds[kinds.len() - 4..].to_vec();
    assert_eq!(tail, ["text-end", "data-exchange", "finish", "[DONE]"]);
    let exchange = &parts[parts.len() - 3]["data"];
    assert_eq!(exchange["answer"]["text"], "Applicants must be 21 to 65.");
    assert_eq!(exchange["answer"]["sources"][0]["reference"], "policy.md#4");

    // Both are kept, as the JSON route keeps them.
    let read = conversation(&app, &p, &vera).await;
    let messages = read.body.as_array().unwrap();
    assert_eq!(messages.len(), 2, "{}", read.body);
    assert_eq!(messages[1]["text"], "Applicants must be 21 to 65.");
}

/// The thinking a stream carries, read from its reasoning parts.
fn thinking_of(parts: &[Value]) -> String {
    parts
        .iter()
        .filter(|p| p["type"] == "reasoning-delta")
        .map(|p| p["delta"].as_str().unwrap())
        .collect()
}

const THINKING: &str = "Section 4 gives the ages. The answer is the range.";

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_reasoning_models_thinking_sent_apart_is_shown_before_the_answer_and_never_kept(
    db: PgPool,
) {
    // As Ollama sends it: a `reasoning` field beside the answer's `content`.
    thinking_is_shown(db, ANSWER, true).await;
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_reasoning_models_thinking_written_in_the_answer_is_shown_and_never_kept(db: PgPool) {
    thinking_is_shown(db, &format!("<think>{THINKING}</think>\n{ANSWER}"), false).await;
}

async fn thinking_is_shown(db: PgPool, answer: &str, apart: bool) {
    {
        let (app, model) = assisted(db.clone(), &[answer]).await;
        if apart {
            *model.thinking.lock().unwrap() = Some(THINKING.to_owned());
        }
        let (_, vera, p, document) = project(&app).await;

        let streamed = ask_streamed(&app, &p, "Who is eligible?", &[&document], &vera).await;
        assert_eq!(streamed.status, StatusCode::OK, "{}", streamed.body);
        let parts = parts(&streamed.body);
        let kinds: Vec<&str> = parts
            .iter()
            .map(|p| p["type"].as_str().unwrap_or("[DONE]"))
            .collect();
        assert_eq!(thinking_of(&parts), THINKING, "apart: {apart}");
        assert!(
            parts
                .iter()
                .filter(|p| p["type"] == "reasoning-delta")
                .count()
                > 1
        );
        // One reasoning part, ended before the answer's text starts.
        let at = |kind: &str| kinds.iter().position(|k| *k == kind).unwrap();
        assert_eq!(kinds.iter().filter(|k| **k == "reasoning-start").count(), 1);
        assert!(at("reasoning-start") < at("reasoning-end"));
        assert!(at("reasoning-end") < at("text-start"));
        let ids: Vec<&Value> = parts
            .iter()
            .filter(|p| {
                p["type"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("reasoning-"))
            })
            .map(|p| &p["id"])
            .collect();
        assert!(ids.windows(2).all(|pair| pair[0] == pair[1]));
        let text: String = parts
            .iter()
            .filter(|p| p["type"] == "text-delta")
            .map(|p| p["delta"].as_str().unwrap())
            .collect();
        assert_eq!(text, "Applicants must be 21 to 65.");
        let tail: Vec<&str> = kinds[kinds.len() - 4..].to_vec();
        assert_eq!(tail, ["text-end", "data-exchange", "finish", "[DONE]"]);

        // Only the question and the checked answer are kept.
        let read = conversation(&app, &p, &vera).await;
        assert!(
            !read.body.to_string().contains("Section 4 gives"),
            "{}",
            read.body
        );
        assert_eq!(read.body[1]["text"], "Applicants must be 21 to 65.");
    }
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_model_that_fails_mid_stream_says_so_and_checks_come_before_the_stream(db: PgPool) {
    let (app, model) = assisted(db.clone(), &[ANSWER]).await;
    let (_, vera, p, document) = project(&app).await;

    // Checked before anything is streamed: the JSON route's status and error.
    let refused = ask_streamed(&app, &p, "", &[&document], &vera).await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{}", refused.body);

    *model.failing.lock().unwrap() = true;
    let failed = ask_streamed(&app, &p, "Who is eligible?", &[&document], &vera).await;
    assert_eq!(failed.status, StatusCode::OK);
    let parts = parts(&failed.body);
    let error = parts.iter().find(|p| p["type"] == "error").unwrap();
    let body: Value = serde_json::from_str(error["errorText"].as_str().unwrap()).unwrap();
    assert_eq!(body["code"], "ASSISTANT_UNAVAILABLE");
    assert_eq!(parts.last().unwrap(), &json!("[DONE]"));
    // The question is kept, as when the JSON route's model does not answer.
    let read = conversation(&app, &p, &vera).await;
    assert_eq!(read.body.as_array().unwrap().len(), 1);
}
