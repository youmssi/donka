#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

use super::*;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use std::sync::{Arc, Mutex};

/// A fake endpoint that answers the recorded bodies in turn, the last one again once spent.
#[derive(Clone)]
struct Endpoint {
    seen: Arc<Mutex<Vec<Value>>>,
    answers: Arc<Vec<(StatusCode, Value)>>,
}

async fn handle(
    State(endpoint): State<Endpoint>,
    Json(body): Json<Value>,
) -> (StatusCode, axum::http::HeaderMap, Json<Value>) {
    let index = {
        let mut seen = endpoint.seen.lock().unwrap();
        seen.push(body);
        seen.len() - 1
    };
    let (status, answer) = endpoint
        .answers
        .get(index)
        .or_else(|| endpoint.answers.last())
        .cloned()
        .unwrap();
    // `"retry_after": n` in a recorded answer becomes the response's Retry-After header.
    let mut headers = axum::http::HeaderMap::new();
    if let Some(seconds) = answer["retry_after"].as_u64() {
        headers.insert("retry-after", seconds.to_string().parse().unwrap());
    }
    (status, headers, Json(answer))
}

async fn serve(answers: Vec<(StatusCode, Value)>) -> (String, Arc<Mutex<Vec<Value>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route("/v1/endpoint", post(handle))
        .with_state(Endpoint {
            seen: seen.clone(),
            answers: Arc::new(answers),
        });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}/v1/endpoint"), seen)
}

fn client(url: &str, protocol: Protocol) -> Client {
    Client::new(Settings {
        url: url.into(),
        api_key: "the-key".into(),
        protocol,
        model: "the-model".into(),
        timeout: Duration::from_secs(5),
        fallbacks: false,
    })
    .unwrap()
    .with_retry_delay(Duration::from_millis(10))
}

/// An answer as Anthropic's Messages API records it.
fn anthropic(text: &str) -> (StatusCode, Value) {
    (
        StatusCode::OK,
        json!({
            "id": "msg_01", "type": "message", "role": "assistant", "model": "claude-test",
            "content": [{ "type": "text", "text": text }],
            "stop_reason": "end_turn", "usage": { "input_tokens": 120, "output_tokens": 40 }
        }),
    )
}

/// An answer as Ollama's OpenAI-compatible endpoint (`/v1/chat/completions`) records it.
fn ollama(text: &str) -> (StatusCode, Value) {
    (
        StatusCode::OK,
        json!({
            "id": "chatcmpl-204", "object": "chat.completion", "created": 1_766_246_400,
            "model": "qwen3:8b", "system_fingerprint": "fp_ollama",
            "choices": [{ "index": 0, "message": { "role": "assistant", "content": text },
                          "finish_reason": "stop" }],
            "usage": { "prompt_tokens": 150, "completion_tokens": 30, "total_tokens": 180 }
        }),
    )
}

fn schema() -> Value {
    json!({
        "type": "object",
        "required": ["threshold", "reason"],
        "properties": {
            "threshold": { "type": "number", "minimum": 0 },
            "reason": { "type": "string", "minLength": 1 }
        },
        "additionalProperties": false
    })
}

fn request(schema: &Value) -> JsonRequest<'_> {
    JsonRequest {
        system: "You read lending policies.",
        prompt: "What is the minimum monthly income?",
        schema,
        name: "income_rule",
        attempts: 3,
    }
}

#[tokio::test]
async fn a_structured_answer_from_ollama_is_asked_with_the_schema_and_checked() {
    let (url, seen) = serve(vec![ollama(
        "{\"threshold\": 1500000, \"reason\": \"Section 3.2 sets 1,500,000 GNF.\"}",
    )])
    .await;
    let schema = schema();
    let answer = client(&url, Protocol::OpenAi)
        .ask_json(&request(&schema))
        .await
        .unwrap();
    assert_eq!(answer.value["threshold"], 1_500_000);
    assert_eq!(answer.model, "qwen3:8b");
    assert_eq!(answer.attempts, 1);
    assert_eq!(
        answer.tokens,
        Tokens {
            input: 150,
            output: 30
        }
    );
    let body = seen.lock().unwrap().pop().unwrap();
    assert_eq!(body["response_format"]["type"], "json_schema");
    assert_eq!(
        body["response_format"]["json_schema"]["name"],
        "income_rule"
    );
    assert_eq!(body["response_format"]["json_schema"]["schema"], schema);
    let system = body["messages"][0]["content"].as_str().unwrap();
    assert!(system.starts_with("You read lending policies."));
    assert!(system.contains("one JSON value only"));
}

#[tokio::test]
async fn a_wrong_answer_goes_back_to_the_model_with_what_is_wrong() {
    let (url, seen) = serve(vec![
        anthropic("Sure! The threshold is 1.5 million."),
        anthropic("```json\n{\"threshold\": -1, \"reason\": \"\"}\n```"),
        anthropic("Here it is: {\"threshold\": 1500000, \"reason\": \"Section 3.2\"} as asked."),
    ])
    .await;
    let schema = schema();
    let answer = client(&url, Protocol::Anthropic)
        .ask_json(&request(&schema))
        .await
        .unwrap();
    assert_eq!(answer.attempts, 3);
    assert_eq!(answer.value["reason"], "Section 3.2");
    // Every attempt counts: three answers of 120 in and 40 out.
    assert_eq!(
        answer.tokens,
        Tokens {
            input: 360,
            output: 120
        }
    );
    let seen = seen.lock().unwrap();
    // The Messages API has no schema field: the instruction and the check hold it.
    assert!(seen[0].get("response_format").is_none());
    let second = seen[1]["messages"].as_array().unwrap();
    assert_eq!(second.len(), 3);
    assert_eq!(second[1]["role"], "assistant");
    assert!(second[2]["content"]
        .as_str()
        .unwrap()
        .contains("the answer is not JSON"));
    let third = seen[2]["messages"].as_array().unwrap();
    assert!(third[4]["content"]
        .as_str()
        .unwrap()
        .contains("does not match the schema"));
}

#[tokio::test]
async fn an_answer_that_never_matches_is_a_typed_error_after_the_last_attempt() {
    let (url, seen) = serve(vec![ollama("{\"threshold\": \"high\"}")]).await;
    let schema = schema();
    let failed = client(&url, Protocol::OpenAi)
        .ask_json(&JsonRequest {
            attempts: 2,
            ..request(&schema)
        })
        .await;
    match failed {
        Err(ModelError::Unstructured { attempts, last }) => {
            assert_eq!(attempts, 2);
            assert!(!last.is_empty());
        }
        other => panic!("expected Unstructured, got {other:?}"),
    }
    assert_eq!(seen.lock().unwrap().len(), 2);

    let invalid = client(&url, Protocol::OpenAi)
        .ask_json(&request(&json!({ "type": 12 })))
        .await;
    assert!(matches!(invalid, Err(ModelError::InvalidSchema(_))));
}

#[tokio::test]
async fn refusals_and_failures_are_not_retried() {
    let (url, seen) = serve(vec![(
        StatusCode::OK,
        json!({ "stop_reason": "refusal", "content": [] }),
    )])
    .await;
    let schema = schema();
    let declined = client(&url, Protocol::Anthropic)
        .ask_json(&request(&schema))
        .await;
    assert!(matches!(declined, Err(ModelError::Declined)));
    assert_eq!(seen.lock().unwrap().len(), 1);

    let (url, _) = serve(vec![(
        StatusCode::UNAUTHORIZED,
        json!({ "error": "bad key" }),
    )])
    .await;
    let refused = client(&url, Protocol::OpenAi).ask("s", "p", None).await;
    assert!(matches!(refused, Err(ModelError::Status(401))));
}

#[tokio::test]
async fn another_model_on_the_same_endpoint() {
    let (url, seen) = serve(vec![ollama("OK")]).await;
    let explain = client(&url, Protocol::OpenAi);
    let authoring = explain.with_model(" qwen3:4b ");
    assert_eq!(explain.settings().model, "the-model");
    assert_eq!(authoring.settings().model, "qwen3:4b");
    authoring.ask("s", "p", Some(8)).await.unwrap();
    let body = seen.lock().unwrap().pop().unwrap();
    assert_eq!(body["model"], "qwen3:4b");
    assert_eq!(body["max_tokens"], 8);
}

#[test]
fn json_is_found_in_what_small_models_answer() {
    assert_eq!(parse_json("{\"a\":1}"), Some(json!({ "a": 1 })));
    assert_eq!(parse_json("```json\n[1,2]\n```"), Some(json!([1, 2])));
    assert_eq!(
        parse_json("The rule: {\"a\": {\"b\": 2}}. Done."),
        Some(json!({ "a": { "b": 2 } }))
    );
    assert_eq!(parse_json("no json here"), None);
}

#[test]
fn settings_are_checked_and_the_key_never_printed() {
    let settings = |url: &str, model: &str| Settings {
        url: url.into(),
        api_key: "the-key".into(),
        protocol: Protocol::OpenAi,
        model: model.into(),
        timeout: Duration::from_secs(1),
        fallbacks: false,
    };
    assert!(Client::new(settings("ftp://llm.bank.example", "m")).is_err());
    assert!(Client::new(settings("https://llm.bank.example", " ")).is_err());
    let client = Client::new(settings("https://llm.bank.example", "m")).unwrap();
    assert!(!format!("{client:?}").contains("the-key"));
}

#[test]
fn a_base_url_gets_its_protocol_path_and_a_full_one_is_kept() {
    let url = |url: &str, protocol: Protocol| {
        Client::new(Settings {
            url: url.into(),
            api_key: "k".into(),
            protocol,
            model: "m".into(),
            timeout: Duration::from_secs(1),
            fallbacks: false,
        })
        .unwrap()
        .settings()
        .url
        .clone()
    };
    assert_eq!(
        url("http://localhost:11434", Protocol::OpenAi),
        "http://localhost:11434/v1/chat/completions"
    );
    assert_eq!(
        url("https://api.openai.com/v1/", Protocol::OpenAi),
        "https://api.openai.com/v1/chat/completions"
    );
    assert_eq!(
        url("https://api.groq.com/openai/v1", Protocol::OpenAi),
        "https://api.groq.com/openai/v1/chat/completions"
    );
    assert_eq!(
        url("https://api.anthropic.com", Protocol::Anthropic),
        "https://api.anthropic.com/v1/messages"
    );
    assert_eq!(
        url("https://api.anthropic.com/v1", Protocol::Anthropic),
        "https://api.anthropic.com/v1/messages"
    );
    assert_eq!(
        url(
            "https://llm.bank.example/v1/chat/completions",
            Protocol::OpenAi
        ),
        "https://llm.bank.example/v1/chat/completions"
    );
    assert_eq!(
        url("https://llm.bank.example/serving/chat", Protocol::OpenAi),
        "https://llm.bank.example/serving/chat"
    );
}

#[tokio::test]
async fn a_busy_endpoint_is_asked_again_after_a_wait() {
    let (url, seen) = serve(vec![
        (
            StatusCode::SERVICE_UNAVAILABLE,
            json!({ "error": "loading the model" }),
        ),
        (
            StatusCode::TOO_MANY_REQUESTS,
            json!({ "error": "slow down", "retry_after": 0 }),
        ),
        ollama("Approved: the income covers the instalment."),
    ])
    .await;
    let answer = client(&url, Protocol::OpenAi)
        .ask("s", "p", None)
        .await
        .unwrap();
    assert_eq!(answer.text, "Approved: the income covers the instalment.");
    assert_eq!(seen.lock().unwrap().len(), 3);

    // Overloaded every time: the last status, after the retries.
    let (url, seen) = serve(vec![(
        StatusCode::from_u16(529).unwrap(),
        json!({ "type": "overloaded_error" }),
    )])
    .await;
    let failed = client(&url, Protocol::Anthropic).ask("s", "p", None).await;
    assert!(matches!(failed, Err(ModelError::Status(529))));
    assert_eq!(seen.lock().unwrap().len(), 1 + RETRIES as usize);
}

#[tokio::test]
async fn an_unreachable_endpoint_is_tried_again_then_reported() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let failed = client(&format!("http://{address}/v1/endpoint"), Protocol::OpenAi)
        .ask("s", "p", None)
        .await;
    assert!(matches!(failed, Err(ModelError::Unreachable)));
}

#[tokio::test]
async fn an_endpoint_refusing_the_schema_format_is_asked_for_plain_json_then_without() {
    let answer = "{\"threshold\": 150000, \"reason\": \"Article 4 sets it.\"}";
    let (url, seen) = serve(vec![
        (
            StatusCode::BAD_REQUEST,
            json!({ "error": "response_format json_schema is not supported" }),
        ),
        (
            StatusCode::BAD_REQUEST,
            json!({ "error": "response_format is not supported" }),
        ),
        ollama(answer),
        ollama(answer),
    ])
    .await;
    let client = client(&url, Protocol::OpenAi);
    let schema = schema();
    let structured = client.ask_json(&request(&schema)).await.unwrap();
    assert_eq!(structured.value["threshold"], 150_000);
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0]["response_format"]["type"], "json_schema");
        assert_eq!(seen[1]["response_format"]["type"], "json_object");
        assert!(seen[2].get("response_format").is_none());
    }
    // The client remembers: the next structured request goes straight without the format.
    client.ask_json(&request(&schema)).await.unwrap();
    assert!(seen.lock().unwrap()[3].get("response_format").is_none());

    // A refused request without a schema is not asked another way.
    let (url, seen) = serve(vec![(
        StatusCode::BAD_REQUEST,
        json!({ "error": "bad model" }),
    )])
    .await;
    let failed = client_for(&url).ask("s", "p", None).await;
    assert!(matches!(failed, Err(ModelError::Status(400))));
    assert_eq!(seen.lock().unwrap().len(), 1);
}

fn client_for(url: &str) -> Client {
    client(url, Protocol::OpenAi)
}

#[tokio::test]
async fn a_reasoning_models_thinking_is_left_out_of_the_answer() {
    let (url, _) = serve(vec![
        ollama("<think>The rule {x} needs care.</think>\n\nThe applicant is declined: arrears."),
        ollama("<think>Plan: return {\"threshold\": 1}</think>{\"threshold\": 150000, \"reason\": \"Article 4.\"}"),
    ])
    .await;
    let client = client(&url, Protocol::OpenAi);
    let answer = client.ask("s", "p", None).await.unwrap();
    assert_eq!(answer.text, "The applicant is declined: arrears.");
    let schema = schema();
    let structured = client.ask_json(&request(&schema)).await.unwrap();
    assert_eq!(structured.value["threshold"], 150_000);
    assert_eq!(structured.attempts, 1);
}

#[tokio::test]
async fn a_picture_goes_with_the_text_in_each_protocols_format() {
    let image = Image {
        media_type: "image/jpeg".into(),
        data: vec![0xFF, 0xD8, 0xFF],
    };
    let (url, seen) = serve(vec![ollama("# Page 1\\n\\n| Tenor | Rate |")]).await;
    let answer = client(&url, Protocol::OpenAi)
        .ask_image("Transcribe.", "Page 1", image.clone(), None)
        .await
        .unwrap();
    assert!(answer.text.starts_with("# Page 1"));
    let body = seen.lock().unwrap().pop().unwrap();
    let parts = &body["messages"][1]["content"];
    assert_eq!(parts[0]["type"], "image_url");
    assert_eq!(parts[0]["image_url"]["url"], "data:image/jpeg;base64,/9j/");
    assert_eq!(parts[1], json!({ "type": "text", "text": "Page 1" }));

    let (url, seen) = serve(vec![anthropic("Page text")]).await;
    client(&url, Protocol::Anthropic)
        .ask_image("Transcribe.", "Page 1", image, None)
        .await
        .unwrap();
    let body = seen.lock().unwrap().pop().unwrap();
    let parts = &body["messages"][0]["content"];
    assert_eq!(parts[0]["source"]["media_type"], "image/jpeg");
    assert_eq!(parts[0]["source"]["data"], "/9j/");
    assert_eq!(parts[1]["text"], "Page 1");
}
