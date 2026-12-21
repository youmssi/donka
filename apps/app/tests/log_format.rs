#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

//! Studio's log lines (DNK-116): one JSON object per line, and one line per request with its
//! method, route template, status, duration and reference. In a test binary of its own: a
//! subscriber set for one test only sees every event when no other test runs beside it.

mod support;

use axum::http::StatusCode;
use donka_db::PgPool;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use support::*;
use tracing_subscriber::layer::SubscriberExt;

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'w> tracing_subscriber::fmt::MakeWriter<'w> for Lines {
    type Writer = Lines;
    fn make_writer(&'w self) -> Self::Writer {
        self.clone()
    }
}

#[sqlx::test(migrator = "donka_db::MIGRATOR")]
async fn each_request_writes_one_json_line_with_the_standard_fields(db: PgPool) {
    let lines = Lines::default();
    let subscriber =
        tracing_subscriber::registry().with(donka_app::telemetry::log_layer(false, lines.clone()));
    let _guard = tracing::subscriber::set_default(subscriber);
    let app = build(db, Arc::new(donka_engine::ZenRuntime::new(1)), BASE);

    let mut req = get(
        &format!("{BASE}/projects/00000000-0000-0000-0000-000000000001"),
        None,
    );
    req.headers_mut()
        .insert("x-request-id", "req-55".parse().unwrap());
    let reply = send(&app.router, req).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);

    let written = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
    let parsed: Vec<Value> = written
        .lines()
        .map(|line| serde_json::from_str(line).expect("every log line is one JSON object"))
        .collect();
    let line = parsed
        .iter()
        .find(|line| line["message"] == "request")
        .unwrap_or_else(|| panic!("a request line in: {written}"));
    assert!(line["timestamp"].is_string());
    assert_eq!(line["level"], "INFO");
    assert_eq!(line["method"], "GET");
    // The template, never the path with its id.
    assert_eq!(line["route"], format!("{BASE}/projects/{{project_id}}"));
    assert_eq!(line["status"], 401);
    assert!(line["durationMs"].is_u64());
    assert_eq!(line["requestId"], "req-55");
    assert!(!written.contains("00000000-0000-0000-0000-000000000001"));
}
