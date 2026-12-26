#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

//! The project's document library (DNK-110): what authoring drafts rules from.

mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use donka_app::auth::{CSRF_HEADER, SESSION_COOKIE};
use donka_db::PgPool;
use donka_licence::Module;
use serde_json::{json, Value};
use support::*;

const EDDIE: &str = "eddie@bank.example";
const VERA: &str = "vera@bank.example";

const POLICY_V1: &str = "# Credit policy\n\n## Article 1 - Income\n\nThe applicant earns at least 150 000 GNF a month.\n\n## Article 2 - Age\n\nThe applicant is 21 or older.\n";
const POLICY_V2: &str = "# Credit policy\n\n## Article 1 - Income\n\nThe applicant earns at least 200 000 GNF a month.\n";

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

async fn upload(app: &TestApp, project: &str, name: &str, bytes: &[u8], session: &str) -> Reply {
    let req = Request::post(format!(
        "{BASE}/projects/{project}/documents?name={}",
        urlencode(name)
    ))
    .header(header::CONTENT_TYPE, "application/octet-stream")
    .header(CSRF_HEADER, "1")
    .header(header::COOKIE, format!("{SESSION_COOKIE}={session}"))
    .body(Body::from(bytes.to_vec()))
    .unwrap();
    send(&app.router, req).await
}

fn urlencode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A project with an editor (Eddie) and a viewer (Vera). Returns the admin's (an owner),
/// Eddie's and Vera's sessions, and the project.
async fn project(app: &TestApp) -> (String, String, String, String) {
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
    (admin, eddie, vera, p)
}

async fn audited(db: &PgPool, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE action = $1")
        .bind(action)
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn editors_upload_versions_that_members_read_split_into_sections(db: PgPool) {
    let app = build(
        db.clone(),
        std::sync::Arc::new(donka_engine::ZenRuntime::new(1)),
        BASE,
    );
    let (_, eddie, vera, p) = project(&app).await;

    let first = upload(&app, &p, "credit-policy.md", POLICY_V1.as_bytes(), &eddie).await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.body);
    assert_eq!(first.body["name"], "credit-policy.md");
    assert_eq!(first.body["version"]["number"], 1);
    assert_eq!(first.body["version"]["format"], "markdown");
    let sections = first.body["sections"].as_array().unwrap();
    let headings: Vec<_> = sections.iter().map(|s| s["heading"].clone()).collect();
    assert!(
        headings.contains(&json!("Article 1 - Income")),
        "{headings:?}"
    );
    assert!(headings.contains(&json!("Article 2 - Age")), "{headings:?}");
    let document = first.body["documentId"].as_str().unwrap().to_owned();

    // The same name makes a new version of the same document.
    let second = upload(&app, &p, "credit-policy.md", POLICY_V2.as_bytes(), &eddie).await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.body);
    assert_eq!(second.body["documentId"], document.as_str());
    assert_eq!(second.body["version"]["number"], 2);

    let listed = call(
        &app,
        "GET",
        &format!("/projects/{p}/documents"),
        None,
        &vera,
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.body);
    assert_eq!(listed.body.as_array().unwrap().len(), 1);
    assert_eq!(listed.body[0]["versions"], 2);
    assert_eq!(listed.body[0]["latest"], 2);

    let versions = call(
        &app,
        "GET",
        &format!("/projects/{p}/documents/{document}/versions"),
        None,
        &vera,
    )
    .await;
    assert_eq!(versions.status, StatusCode::OK, "{}", versions.body);
    let numbers: Vec<_> = versions.body["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["number"].as_i64().unwrap())
        .collect();
    assert_eq!(numbers, [2, 1]);

    // Viewers read: the latest by default, an earlier version on request; each reading audited.
    let latest = call(
        &app,
        "GET",
        &format!("/projects/{p}/documents/{document}"),
        None,
        &vera,
    )
    .await;
    assert_eq!(latest.status, StatusCode::OK, "{}", latest.body);
    assert!(latest.body.to_string().contains("200 000 GNF"));
    let earlier = call(
        &app,
        "GET",
        &format!("/projects/{p}/documents/{document}?version=1"),
        None,
        &vera,
    )
    .await;
    assert_eq!(earlier.status, StatusCode::OK, "{}", earlier.body);
    assert!(earlier.body.to_string().contains("150 000 GNF"));
    let missing = call(
        &app,
        "GET",
        &format!("/projects/{p}/documents/{document}?version=9"),
        None,
        &vera,
    )
    .await;
    assert_error(
        &missing,
        StatusCode::NOT_FOUND,
        "DOCUMENT_VERSION_NOT_FOUND",
    );
    assert_eq!(audited(&db, "authoring_document.uploaded").await, 2);
    assert_eq!(audited(&db, "authoring_document.read").await, 2);

    // The text is only kept sealed.
    let stored: Vec<Vec<u8>> =
        sqlx::query_scalar("SELECT payload FROM authoring_document_versions")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(stored.len(), 2);
    for payload in stored {
        assert!(!String::from_utf8_lossy(&payload).contains("GNF"));
    }
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn viewers_cannot_upload_and_only_owners_delete(db: PgPool) {
    let app = build(
        db.clone(),
        std::sync::Arc::new(donka_engine::ZenRuntime::new(1)),
        BASE,
    );
    let (admin, eddie, vera, p) = project(&app).await;

    let refused = upload(&app, &p, "policy.md", POLICY_V1.as_bytes(), &vera).await;
    assert_error(&refused, StatusCode::FORBIDDEN, "FORBIDDEN");

    let uploaded = upload(&app, &p, "policy.md", POLICY_V1.as_bytes(), &eddie).await;
    let document = uploaded.body["documentId"].as_str().unwrap().to_owned();
    let path = format!("/projects/{p}/documents/{document}");

    let refused = call(&app, "DELETE", &path, None, &eddie).await;
    assert_error(&refused, StatusCode::FORBIDDEN, "FORBIDDEN");

    let deleted = call(&app, "DELETE", &path, None, &admin).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    assert_eq!(audited(&db, "authoring_document.deleted").await, 1);
    let gone = call(&app, "GET", &path, None, &vera).await;
    assert_error(&gone, StatusCode::NOT_FOUND, "DOCUMENT_NOT_FOUND");
    let versions: i64 = sqlx::query_scalar("SELECT count(*) FROM authoring_document_versions")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(versions, 0);

    let malformed = call(
        &app,
        "GET",
        &format!("/projects/{p}/documents/not-an-id"),
        None,
        &vera,
    )
    .await;
    assert_error(&malformed, StatusCode::NOT_FOUND, "DOCUMENT_NOT_FOUND");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn files_that_cannot_be_read_are_refused_before_anything_is_kept(db: PgPool) {
    let app = build(
        db.clone(),
        std::sync::Arc::new(donka_engine::ZenRuntime::new(1)),
        BASE,
    );
    let (_, eddie, _, p) = project(&app).await;

    let large = vec![b'a'; LIBRARY_MAX_BYTES + 1];
    let refused = upload(&app, &p, "large.txt", &large, &eddie).await;
    assert_error(
        &refused,
        StatusCode::PAYLOAD_TOO_LARGE,
        "DOCUMENT_TOO_LARGE",
    );
    assert_eq!(refused.body["details"]["maxBytes"], LIBRARY_MAX_BYTES);

    let picture = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    let refused = upload(&app, &p, "scan.png", &picture, &eddie).await;
    assert_error(
        &refused,
        StatusCode::UNPROCESSABLE_ENTITY,
        "DOCUMENT_UNREADABLE",
    );
    // A picture needs a document reader, and this installation has none.
    assert_eq!(refused.body["details"]["reason"], "no_text");

    let refused = upload(&app, &p, "notes.bin", &[0, 1, 2, 3, 0xff], &eddie).await;
    assert_error(
        &refused,
        StatusCode::UNPROCESSABLE_ENTITY,
        "DOCUMENT_UNREADABLE",
    );
    assert_eq!(refused.body["details"]["reason"], "unknown_format");

    let refused = upload(&app, &p, "   ", POLICY_V1.as_bytes(), &eddie).await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{}", refused.body);

    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM authoring_documents")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(kept, 0);
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn the_library_is_part_of_authoring(db: PgPool) {
    let app = with_modules(db, &[Module::Analysis]);
    let admin = signed_in_admin(&app).await;
    let p = call(
        &app,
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
    let refused = call(
        &app,
        "GET",
        &format!("/projects/{p}/documents"),
        None,
        &admin,
    )
    .await;
    assert_error(&refused, StatusCode::FORBIDDEN, "MODULE_OFF");
}

/// A fake vision model on the OpenAI protocol: answers every request with `text`, and counts
/// the pictures it is sent.
async fn vision_model(
    text: &'static str,
) -> (String, std::sync::Arc<std::sync::Mutex<Vec<Value>>>) {
    use axum::routing::post;
    let sent: std::sync::Arc<std::sync::Mutex<Vec<Value>>> = Default::default();
    let kept = sent.clone();
    let app = axum::Router::new().route(
        "/v1/chat/completions",
        post(move |axum::Json(body): axum::Json<Value>| {
            let kept = kept.clone();
            async move {
                kept.lock().unwrap().push(body);
                axum::Json(json!({
                    "model": "qwen2.5vl:7b",
                    "choices": [{ "index": 0, "finish_reason": "stop",
                        "message": { "role": "assistant", "content": text } }],
                    "usage": { "prompt_tokens": 900, "completion_tokens": 120 }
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
    (url, sent)
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_photographed_page_is_read_by_the_vision_model_and_says_who_read_it(db: PgPool) {
    let (url, sent) = vision_model(
        "# Credit policy\n\n## Article 1 - Income\n\nThe applicant earns at least 150 000 GNF a month.\n",
    )
    .await;
    let app = with_explainer(
        db.clone(),
        donka_explain::Settings {
            url,
            api_key: "ollama".into(),
            protocol: donka_explain::Protocol::OpenAi,
            model: "qwen2.5vl:7b".into(),
            timeout: std::time::Duration::from_secs(10),
            fallbacks: false,
        },
    );
    let (_, eddie, vera, p) = project(&app).await;

    let picture = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    let read = upload(&app, &p, "policy-page.png", &picture, &eddie).await;
    assert_eq!(read.status, StatusCode::CREATED, "{}", read.body);
    assert_eq!(read.body["version"]["format"], "image");
    assert_eq!(read.body["version"]["readBy"], "vision");
    assert_eq!(read.body["version"]["pages"][0]["page"], 1);
    assert_eq!(read.body["version"]["pages"][0]["flagged"], false);
    let headings: Vec<_> = read.body["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["heading"].clone())
        .collect();
    assert!(
        headings.contains(&json!("Article 1 - Income")),
        "{headings:?}"
    );

    // The picture went to the model as a picture, in the protocol's form.
    let sent = sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    let parts = sent[0]["messages"][1]["content"].as_array().unwrap();
    assert!(
        parts.iter().any(|part| part["type"] == "image_url"
            && part["image_url"]["url"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,")),
        "{parts:?}"
    );

    let listed = call(
        &app,
        "GET",
        &format!("/projects/{p}/documents"),
        None,
        &vera,
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.body);
    assert_eq!(listed.body[0]["readBy"], "vision");
    assert_eq!(listed.body[0]["flaggedPages"], 0);

    // Markdown is still read by Studio itself.
    let text = upload(&app, &p, "credit-policy.md", POLICY_V1.as_bytes(), &eddie).await;
    assert_eq!(text.body["version"]["readBy"], "studio");
    assert_eq!(text.body["version"]["pages"], json!([]));
}
