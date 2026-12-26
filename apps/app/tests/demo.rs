//! The demo option (DNK-64): at the first start, the retail-credit pack is imported, released
//! and deployed to staging as the first administrator.
#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

mod support;

use axum::http::StatusCode;
use donka_app::demo;
use donka_db::PgPool;
use serde_json::Value;
use support::*;

async fn json(app: &TestApp, path: &str, session: &str) -> Value {
    let reply = send(&app.router, get(&format!("{BASE}{path}"), Some(session))).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn the_demo_releases_the_pack_to_staging(db: PgPool) {
    let app = with_database(db);
    let admin = signed_in_admin(&app).await;
    let catalogue = catalogue();

    let key = demo::set_up(
        &app.identity,
        &app.projects,
        &app.packs,
        &app.releases,
        &catalogue,
        ADMIN_EMAIL,
        None,
    )
    .await
    .unwrap();
    assert_eq!(key, "retail-credit");
    app.releases.publish_due().await.unwrap();

    let project = json(&app, "/projects/by-key/retail-credit", &admin).await;
    let id = project["id"].as_str().unwrap();
    let decisions = json(&app, &format!("/projects/{id}/decisions"), &admin).await;
    let keys: Vec<_> = decisions["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["key"].as_str().unwrap().to_owned())
        .collect();
    assert!(keys.contains(&"credit-application".to_owned()), "{keys:?}");

    // Its first release is live on staging, so the installed Runtime serves it.
    let environments = json(&app, &format!("/projects/{id}/environments"), &admin).await;
    let staging = environments
        .as_array()
        .or(environments["items"].as_array())
        .unwrap()
        .iter()
        .find(|e| e["environment"] == "staging")
        .unwrap()
        .clone();
    assert_eq!(staging["live"]["releaseVersion"], "1.0.0", "{staging}");
    assert_eq!(staging["live"]["status"], "published", "{staging}");

    // The Get started checklist shows the demo project's progress.
    let checklist = json(&app, "/onboarding", &admin).await;
    let done: Vec<_> = checklist["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["done"] == true)
        .map(|s| s["key"].clone())
        .collect();
    assert!(done.len() >= 3, "{checklist}");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn the_demo_needs_an_administrator(db: PgPool) {
    let app = with_database(db);
    signed_in_admin(&app).await;
    signed_in_user(&app, "grace@bank.example", false).await;
    for email in ["grace@bank.example", "nobody@bank.example"] {
        let failed = demo::set_up(
            &app.identity,
            &app.projects,
            &app.packs,
            &app.releases,
            &catalogue(),
            email,
            None,
        )
        .await;
        assert!(failed.is_err(), "{email}");
    }
}

/// The public demo (DNK-105): Studio set up as `donka-admin init --demo`, with visitors admitted.
async fn public_demo(db: PgPool) -> (TestApp, String) {
    let app = with_demo_visitors(db);
    let admin = signed_in_admin(&app).await;
    demo::set_up(
        &app.identity,
        &app.projects,
        &app.packs,
        &app.releases,
        &catalogue(),
        ADMIN_EMAIL,
        Some(&format!("{PUBLIC_URL}/demo-bureau/report")),
    )
    .await
    .unwrap();
    // At every start: the second changes nothing.
    for _ in 0..2 {
        demo::admit_visitors(&app.identity, &app.projects, ADMIN_EMAIL)
            .await
            .unwrap();
    }
    (app, admin)
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn a_visitor_tries_the_demo_without_signing_up(db: PgPool) {
    let (app, _) = public_demo(db).await;
    let installation = send(&app.router, get(&format!("{BASE}/installation"), None)).await;
    assert_eq!(
        installation.body["demoVisitors"], true,
        "{}",
        installation.body
    );
    assert_eq!(installation.body["freePlan"], true, "{}", installation.body);

    let reply = send(
        &app.router,
        post(&format!("{BASE}/auth/demo"), &serde_json::json!({}), None),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["email"], "visitor@demo.invalid");
    assert_eq!(reply.body["isAdmin"], false);
    let visitor = session_from(&reply);

    // An editor of the demo project, and nothing more.
    let project = json(&app, "/projects/by-key/retail-credit", &visitor).await;
    assert_eq!(project["role"], "editor", "{project}");
    let projects = json(&app, "/projects", &visitor).await;
    assert_eq!(projects["items"].as_array().unwrap().len(), 1, "{projects}");
    let runtimes = send(
        &app.router,
        get(&format!("{BASE}/decision-log/tokens"), Some(&visitor)),
    )
    .await;
    assert_eq!(runtimes.status, StatusCode::FORBIDDEN, "{}", runtimes.body);

    // A second visitor signs in to the same account, alongside the first.
    let second = send(
        &app.router,
        post(&format!("{BASE}/auth/demo"), &serde_json::json!({}), None),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.body);
    json(&app, "/auth/me", &visitor).await;
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn one_visitor_cannot_lock_the_next_out(db: PgPool) {
    let (app, _) = public_demo(db).await;
    let reply = send(
        &app.router,
        post(&format!("{BASE}/auth/demo"), &serde_json::json!({}), None),
    )
    .await;
    let visitor = session_from(&reply);
    let enrol = send(
        &app.router,
        post(
            &format!("{BASE}/account/second-step/enrolment"),
            &serde_json::json!({}),
            Some(&visitor),
        ),
    )
    .await;
    assert_eq!(enrol.status, StatusCode::FORBIDDEN, "{}", enrol.body);

    // No password reset is ever sent for it, and no password signs in to it.
    let reset = send(
        &app.router,
        post(
            &format!("{BASE}/auth/password-reset"),
            &serde_json::json!({ "email": "visitor@demo.invalid" }),
            None,
        ),
    )
    .await;
    assert!(reset.status.is_success(), "{}", reset.body);
    assert_eq!(deliver(&app).await, 0);
    let password = sign_in(&app, "visitor@demo.invalid", "any password at all").await;
    assert_eq!(
        password.status,
        StatusCode::UNAUTHORIZED,
        "{}",
        password.body
    );
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn an_installation_without_visitors_never_offers_the_demo(db: PgPool) {
    let app = with_database(db);
    let installation = send(&app.router, get(&format!("{BASE}/installation"), None)).await;
    assert_eq!(
        installation.body["demoVisitors"], false,
        "{}",
        installation.body
    );
    assert_eq!(
        installation.body["freePlan"], false,
        "{}",
        installation.body
    );
    let reply = send(
        &app.router,
        post(&format!("{BASE}/auth/demo"), &serde_json::json!({}), None),
    )
    .await;
    assert_error(&reply, StatusCode::NOT_FOUND, "NOT_FOUND");
}

fn bureau_request(key: Option<&str>, national_id: &str) -> axum::http::Request<axum::body::Body> {
    let mut request = axum::http::Request::post("/demo-bureau/report")
        .header(axum::http::header::CONTENT_TYPE, "application/json");
    if let Some(key) = key {
        request = request.header("x-api-key", key);
    }
    request
        .body(axum::body::Body::from(
            serde_json::json!({ "nationalId": national_id }).to_string(),
        ))
        .unwrap()
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn the_public_demo_serves_its_bureau_and_its_connector_calls_it(db: PgPool) {
    let (app, admin) = public_demo(db).await;
    let answer = send(
        &app.router,
        bureau_request(Some(DEMO_BUREAU_KEY), "CM123459"),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    assert_eq!(answer.body["checked"], true, "{}", answer.body);
    let refused = send(&app.router, bureau_request(Some("another key"), "CM123459")).await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED, "{}", refused.body);
    let refused = send(&app.router, bureau_request(None, "CM123459")).await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED, "{}", refused.body);

    // The demo project's connector calls Studio's bureau, not the Docker install's service.
    let project = json(&app, "/projects/by-key/retail-credit", &admin).await;
    let id = project["id"].as_str().unwrap();
    let decisions = json(&app, &format!("/projects/{id}/decisions"), &admin).await;
    let application = decisions["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["key"] == "credit-application")
        .unwrap();
    let decision = json(
        &app,
        &format!(
            "/projects/{id}/decisions/{}",
            application["id"].as_str().unwrap()
        ),
        &admin,
    )
    .await;
    let graph = decision["content"].to_string();
    assert!(
        graph.contains(&format!("{PUBLIC_URL}/demo-bureau/report")),
        "{graph}"
    );
    assert!(!graph.contains(demo::BUREAU_URL), "{graph}");
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn an_installation_without_the_bureau_key_serves_no_bureau(db: PgPool) {
    let app = with_database(db);
    let reply = send(
        &app.router,
        bureau_request(Some(DEMO_BUREAU_KEY), "CM123459"),
    )
    .await;
    assert_ne!(reply.status, StatusCode::OK, "{}", reply.body);
}

/// The demo on one machine (DNK-108): Studio writes the two tokens Fieldkit needs, once.
#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn the_demo_wires_fieldkit_once(db: PgPool) {
    let app = with_database(db);
    let admin = signed_in_admin(&app).await;
    demo::set_up(
        &app.identity,
        &app.projects,
        &app.packs,
        &app.releases,
        &catalogue(),
        ADMIN_EMAIL,
        None,
    )
    .await
    .unwrap();
    let dir = std::env::temp_dir().join(format!("donka-fieldkit-{}", uuid::Uuid::new_v4()));
    let wire = || {
        demo::wire_fieldkit(
            &app.identity,
            &app.projects,
            &app.releases,
            &app.decision_log,
            ADMIN_EMAIL,
            &dir,
        )
    };
    assert_eq!(wire().await.unwrap(), donka_app::wiring::Wired::Issued);
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let runtime_token = read(demo::FIELDKIT_RUNTIME_TOKEN);
    let studio_token = read(demo::FIELDKIT_STUDIO_TOKEN);
    assert!(runtime_token.starts_with("dnk_"), "{runtime_token}");
    assert!(!studio_token.is_empty() && studio_token != runtime_token);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(dir.join(demo::FIELDKIT_STUDIO_TOKEN))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "readable by its owner only");
    }

    // A second start changes nothing.
    assert_eq!(wire().await.unwrap(), donka_app::wiring::Wired::Already);
    assert_eq!(read(demo::FIELDKIT_RUNTIME_TOKEN), runtime_token);

    // Both are listed under Fieldkit's name: the Runtime token on the demo project's staging,
    // the decision-log token among the installation's.
    let project = json(&app, "/projects/by-key/retail-credit", &admin).await;
    let id = project["id"].as_str().unwrap();
    for path in [
        format!("/projects/{id}/environments/staging/tokens"),
        "/decision-log/tokens".to_owned(),
    ] {
        let tokens = json(&app, &path, &admin).await;
        let names: Vec<_> = tokens
            .as_array()
            .or(tokens["items"].as_array())
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap_or_default().to_owned())
            .collect();
        assert!(
            names.contains(&demo::FIELDKIT_TOKEN_NAME.to_owned()),
            "{path}: {names:?}"
        );
    }
}
