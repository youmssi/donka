#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

//! The span of a model call, read through a subscriber that keeps every field recorded. It is the
//! process's global subscriber, set once (a scoped one misses spans whose callsite another test
//! registered first), and keeps only the spans of this module's model.

use crate::{Client, Protocol, Settings};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::Subscriber;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

type Fields = Arc<Mutex<BTreeMap<String, String>>>;

/// The model these tests call, so other tests' spans are left out.
const MODEL: &str = "trace-test-model";

struct Keep {
    fields: Fields,
    spans: Mutex<std::collections::BTreeSet<u64>>,
}

static FIELDS: std::sync::OnceLock<Fields> = std::sync::OnceLock::new();

fn fields() -> Fields {
    FIELDS
        .get_or_init(|| {
            let fields: Fields = Arc::default();
            let keep = Keep {
                fields: fields.clone(),
                spans: Mutex::default(),
            };
            tracing::subscriber::set_global_default(tracing_subscriber::registry().with(keep))
                .unwrap();
            fields
        })
        .clone()
}

struct ModelOf(bool);

impl Visit for ModelOf {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "gen_ai.request.model" && format!("{value:?}") == MODEL {
            self.0 = true;
        }
    }
}

struct Writer<'a>(&'a Fields);

impl Visit for Writer<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0
            .lock()
            .unwrap()
            .insert(field.name().to_owned(), format!("{value:?}"));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.0
            .lock()
            .unwrap()
            .insert(field.name().to_owned(), value.to_owned());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.0
            .lock()
            .unwrap()
            .insert(field.name().to_owned(), value.to_string());
    }
}

impl<S: Subscriber> Layer<S> for Keep {
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, _: Context<'_, S>) {
        let mut ours = ModelOf(false);
        attrs.record(&mut ours);
        if attrs.metadata().name() == "gen_ai.chat" && ours.0 {
            self.spans.lock().unwrap().insert(id.into_u64());
            attrs.record(&mut Writer(&self.fields));
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, _: Context<'_, S>) {
        if self.spans.lock().unwrap().contains(&id.into_u64()) {
            values.record(&mut Writer(&self.fields));
        }
    }
}

async fn endpoint(status: u16) -> String {
    use axum::routing::post;
    let app = axum::Router::new().route(
        "/v1/chat/completions",
        post(move || async move {
            let body = json!({
                "model": "qwen3:8b-q4",
                "choices": [{ "index": 0, "finish_reason": "stop",
                    "message": { "role": "assistant", "content": "Applicants of 21 or older." } }],
                "usage": { "prompt_tokens": 120, "completion_tokens": 8 }
            });
            (
                axum::http::StatusCode::from_u16(status).unwrap(),
                axum::Json(body),
            )
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{address}/v1/chat/completions")
}

fn client(url: String) -> Client {
    Client::new(Settings {
        url,
        api_key: "ollama".into(),
        protocol: Protocol::OpenAi,
        model: MODEL.into(),
        timeout: Duration::from_secs(5),
        fallbacks: false,
    })
    .unwrap()
}

/// The tests change the process-wide content setting: one at a time.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn traced(status: u16, content: bool) -> BTreeMap<String, String> {
    let _one = ONE_AT_A_TIME.lock().await;
    let fields = fields();
    fields.lock().unwrap().clear();
    super::record_content(content);
    let client = client(endpoint(status).await);
    let _ = client
        .ask("You answer briefly.", "Who is eligible?", None)
        .await;
    super::record_content(false);
    let kept = fields.lock().unwrap().clone();
    kept
}

#[tokio::test(flavor = "current_thread")]
async fn a_call_is_a_genai_client_span_without_its_text() {
    let span = traced(200, false).await;
    assert_eq!(span["otel.name"], format!("chat {MODEL}"), "{span:?}");
    assert_eq!(span["otel.kind"], "client");
    assert_eq!(span["gen_ai.operation.name"], "chat");
    assert_eq!(span["gen_ai.provider.name"], "openai");
    assert_eq!(span["gen_ai.request.model"], MODEL);
    assert_eq!(span["gen_ai.response.model"], "qwen3:8b-q4");
    assert_eq!(span["gen_ai.usage.input_tokens"], "120");
    assert_eq!(span["gen_ai.usage.output_tokens"], "8");
    assert_eq!(span["server.address"], "127.0.0.1");
    // The prompt and the answer stay out unless the installation asks.
    assert!(!span.contains_key("gen_ai.input.messages"), "{span:?}");
    assert!(!span.contains_key("gen_ai.output.messages"));
    assert!(!span.values().any(|v| v.contains("Who is eligible")));
}

#[tokio::test(flavor = "current_thread")]
async fn the_text_goes_on_the_span_when_the_installation_asks() {
    let span = traced(200, true).await;
    let input: Value = serde_json::from_str(&span["gen_ai.input.messages"]).unwrap();
    assert_eq!(input[0]["role"], "user");
    assert_eq!(input[0]["parts"][0]["content"], "Who is eligible?");
    let output: Value = serde_json::from_str(&span["gen_ai.output.messages"]).unwrap();
    assert_eq!(
        output[0]["parts"][0]["content"],
        "Applicants of 21 or older."
    );
    assert!(span["gen_ai.system_instructions"].contains("You answer briefly."));
}

#[tokio::test(flavor = "current_thread")]
async fn a_refused_call_says_why_as_its_error_type() {
    let span = traced(400, false).await;
    assert_eq!(span["otel.status_code"], "error");
    assert_eq!(span["error.type"], "400");
    assert!(!span.contains_key("gen_ai.usage.input_tokens"));
}
