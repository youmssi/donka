//! The customer's language model, as Studio reaches it (DNK-109, ADR-013).
//!
//! One client serves explanations (DNK-19) and authoring, on the endpoint, protocol and key the
//! installation configures. Two request formats are spoken, as endpoints differ:
//! - [`Protocol::Anthropic`]: Anthropic's Messages API (`POST …/v1/messages`).
//! - [`Protocol::OpenAi`]: OpenAI-compatible chat completions (`POST …/v1/chat/completions`),
//!   which Ollama and most self-hosted models serve.
//!
//! [`Client::ask`] returns text. [`Client::ask_json`] returns JSON that matches a schema: the
//! OpenAI-compatible protocol is asked for its JSON output with the schema, and both protocols get
//! a JSON-only instruction; the answer is parsed and checked against the schema, and what fails
//! goes back to the model with the errors, a bounded number of times. A small local model is held
//! to the same format as a paid one, or the caller gets [`ModelError::Unstructured`].
//!
//! So that a model works once it is plugged in, whatever serves it:
//! - an endpoint given as a base URL (`http://localhost:11434`, `https://api.openai.com/v1`) gets
//!   its protocol's path;
//! - an endpoint that refuses the JSON Schema output format is asked for plain JSON output, then
//!   for none, and the client remembers what it accepts;
//! - a busy or briefly unreachable endpoint (HTTP 408, 429, 500, 502, 503, 504, 529, or a refused
//!   connection) is asked again after a wait, `Retry-After` when it says one;
//! - a reasoning model's thinking (`<think>…</think>`) is left out of the answer.
//!
//! [`Client::ask_json_streaming`] asks the same way with the endpoint's streamed answer
//! (server-sent events on both protocols), and hands each piece of text to the caller as it
//! arrives, so a person sees an answer being written; [`streamed_field`] reads a string field of
//! the JSON written so far. An endpoint that answers in one piece instead is read as one piece.

pub mod trace;

use reqwest::Url;
use serde_json::{json, Value};
use std::str::FromStr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Room for the model's reasoning and its answer, on the Messages API (which requires a limit).
pub const MAX_TOKENS: u32 = 16_000;
/// How many times a structured answer is asked for before giving up, unless the caller says.
pub const DEFAULT_ATTEMPTS: u32 = 3;
pub const ANTHROPIC_VERSION: &str = "2023-06-01";
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// The most of a schema error list sent back to the model.
const MAX_ERRORS: usize = 10;
/// How many times a busy or briefly unreachable endpoint is asked again, after the first request.
pub const RETRIES: u32 = 2;
/// The first wait before asking a busy endpoint again; it doubles at each retry.
pub const RETRY_DELAY: Duration = Duration::from_secs(1);
/// The longest wait an endpoint's `Retry-After` is followed for.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(30);
/// The statuses that say the endpoint is busy or briefly down, not that the request is wrong.
const TRANSIENT: [u16; 7] = [408, 429, 500, 502, 503, 504, 529];

/// The request format the endpoint speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Anthropic,
    OpenAi,
}

impl FromStr for Protocol {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "anthropic" => Ok(Self::Anthropic),
            "openai" => Ok(Self::OpenAi),
            _ => Err("must be anthropic or openai".into()),
        }
    }
}

/// Where and how to reach the model.
#[derive(Clone, PartialEq)]
pub struct Settings {
    /// The endpoint requests are posted to, e.g. `https://api.anthropic.com/v1/messages`.
    pub url: String,
    /// Sent as `x-api-key` (Anthropic) or `Authorization: Bearer` (OpenAI). A secret.
    pub api_key: String,
    pub protocol: Protocol,
    pub model: String,
    /// The longest wait for the whole answer when it is not streamed, and for each piece of a
    /// streamed answer, so a long answer that keeps coming is never cut off.
    pub timeout: Duration,
    /// Messages API only: let the endpoint answer a declined request with
    /// another model (`fallbacks: "default"`). Only Anthropic's own API accepts it.
    pub fallbacks: bool,
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Settings")
            .field("url", &self.url)
            .field("api_key", &"…")
            .field("protocol", &self.protocol)
            .field("model", &self.model)
            .field("timeout", &self.timeout)
            .field("fallbacks", &self.fallbacks)
            .finish()
    }
}

/// What the model answered, as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub text: String,
    /// The model that answered, as the endpoint names it.
    pub model: String,
    /// What the request cost, as the endpoint reports it; zero when it reports nothing.
    pub tokens: Tokens,
}

/// Tokens read and written, as the endpoint counts them (DNK-113 reports them per model).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
}

impl std::ops::AddAssign for Tokens {
    fn add_assign(&mut self, other: Self) {
        self.input += other.input;
        self.output += other.output;
    }
}

/// A structured answer that matches the schema asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Structured {
    pub value: Value,
    /// The model that answered, as the endpoint names it.
    pub model: String,
    /// How many requests it took, the first included.
    pub attempts: u32,
    /// The tokens of every request it took.
    pub tokens: Tokens,
}

/// What a streamed request reports as it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Streamed<'a> {
    /// A request starts: the text of an earlier one (a retry, or an answer that did not match
    /// the schema) is no longer the answer.
    Restart,
    /// The next piece of the answer's text, as the endpoint sent it.
    Text(&'a str),
    /// The next piece of a reasoning model's thinking, sent apart from the answer: the
    /// OpenAI-compatible `reasoning` (Ollama, vLLM) or `reasoning_content` field, or the Messages
    /// API's thinking. It is never part of the answer. A model that writes its thinking in the
    /// answer between `<think>` tags sends it as text: [`streamed_thinking`] reads it there.
    Thinking(&'a str),
}

/// Where a streamed request reports, when there is one.
pub type OnStream<'a> = Option<&'a mut (dyn FnMut(Streamed<'_>) + Send)>;

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("the language model could not be reached")]
    Unreachable,
    #[error("the language model answered HTTP {0}")]
    Status(u16),
    #[error("the language model declined to answer")]
    Declined,
    #[error("the language model's answer could not be read")]
    Unreadable,
    /// After every attempt, the answer was still not JSON matching the schema.
    #[error("the language model gave no answer matching the expected format after {attempts} attempts: {last}")]
    Unstructured { attempts: u32, last: String },
    /// The schema the caller gave is not a JSON Schema.
    #[error("invalid schema: {0}")]
    InvalidSchema(String),
}

/// One message of a conversation with the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: String,
    /// Pictures sent with the text, for a model that reads them (a page of a scanned document).
    pub images: Vec<Image>,
}

/// A picture as the model receives it.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    /// `image/jpeg` or `image/png`.
    pub media_type: String,
    pub data: Vec<u8>,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Image")
            .field("media_type", &self.media_type)
            .field("bytes", &self.data.len())
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

impl Role {
    fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

impl Message {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: content.into(),
            images: Vec::new(),
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: content.into(),
            images: Vec::new(),
        }
    }
}

/// A request for a structured answer.
#[derive(Debug, Clone)]
pub struct JsonRequest<'a> {
    pub system: &'a str,
    pub prompt: &'a str,
    /// A JSON Schema the answer must match; a short name for it (letters, digits, `_`, `-`).
    pub schema: &'a Value,
    pub name: &'a str,
    /// How many requests at most, the first included; at least one.
    pub attempts: u32,
}

/// How an OpenAI-compatible endpoint is asked for a structured answer, from the strictest; a
/// client that meets an endpoint refusing one moves to the next, for good.
const JSON_SCHEMA: u8 = 0;
const JSON_OBJECT: u8 = 1;
const JSON_PROMPT: u8 = 2;

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    settings: Settings,
    /// The structured-output format the endpoint accepts (OpenAI-compatible protocol), shared by
    /// the client's clones.
    json_mode: Arc<AtomicU8>,
    retry_delay: Duration,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl Client {
    pub fn new(mut settings: Settings) -> Result<Self, String> {
        let url = Url::parse(&settings.url).map_err(|err| err.to_string())?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err("must start with http:// or https://".into());
        }
        settings.url = endpoint(url, settings.protocol);
        if settings.model.trim().is_empty() {
            return Err("names no model".into());
        }
        // The timeout bounds each wait for the endpoint (connecting, then every piece it sends),
        // not the whole answer: a streamed answer may take minutes while pieces keep arriving.
        // A request that is not streamed is bounded as a whole in `send_once`.
        let http = reqwest::Client::builder()
            .connect_timeout(settings.timeout)
            .read_timeout(settings.timeout)
            .build()
            .map_err(|err| err.to_string())?;
        Ok(Self {
            http,
            settings,
            json_mode: Arc::new(AtomicU8::new(JSON_SCHEMA)),
            retry_delay: RETRY_DELAY,
        })
    }

    /// The first wait before asking a busy endpoint again (tests shorten it).
    #[must_use]
    pub fn with_retry_delay(mut self, delay: Duration) -> Self {
        self.retry_delay = delay;
        self
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The same endpoint, protocol and key with another model (`DONKA_AUTHORING_MODEL`).
    #[must_use]
    pub fn with_model(&self, model: &str) -> Self {
        let mut client = self.clone();
        model.trim().clone_into(&mut client.settings.model);
        client
    }

    /// Asks once and returns the text. `limit` caps the answer's tokens; without it, the
    /// Messages API gets [`MAX_TOKENS`] and an OpenAI-compatible endpoint its own default.
    pub async fn ask(
        &self,
        system: &str,
        prompt: &str,
        limit: Option<u32>,
    ) -> Result<Answer, ModelError> {
        self.send(system, &[Message::user(prompt)], limit, None, &mut None)
            .await
    }

    /// Asks once about a picture (a vision model reading a scanned page) and returns the text.
    pub async fn ask_image(
        &self,
        system: &str,
        prompt: &str,
        image: Image,
        limit: Option<u32>,
    ) -> Result<Answer, ModelError> {
        let mut message = Message::user(prompt);
        message.images.push(image);
        self.send(system, &[message], limit, None, &mut None).await
    }

    /// Asks for JSON matching `request.schema`. An answer that is not JSON, or does not match,
    /// goes back to the model with what is wrong, up to `request.attempts` requests in all.
    pub async fn ask_json(&self, request: &JsonRequest<'_>) -> Result<Structured, ModelError> {
        self.structured(request, &mut None).await
    }

    /// [`Client::ask_json`], with the endpoint's streamed answer: `on` gets
    /// [`Streamed::Restart`] when each request starts, [`Streamed::Thinking`] for each piece of a
    /// reasoning model's thinking and [`Streamed::Text`] for each piece of the answer as it
    /// arrives. The result is checked exactly as [`Client::ask_json`] checks it.
    pub async fn ask_json_streaming(
        &self,
        request: &JsonRequest<'_>,
        on: &mut (dyn FnMut(Streamed<'_>) + Send),
    ) -> Result<Structured, ModelError> {
        self.structured(request, &mut Some(on)).await
    }

    async fn structured(
        &self,
        request: &JsonRequest<'_>,
        on: &mut OnStream<'_>,
    ) -> Result<Structured, ModelError> {
        let validator = jsonschema::draft7::new(request.schema)
            .map_err(|err| ModelError::InvalidSchema(err.to_string()))?;
        let system = format!(
            "{}\n\nAnswer with one JSON value only, matching this JSON Schema, with no text \
             before or after it and no Markdown:\n{}",
            request.system, request.schema
        );
        let mut messages = vec![Message::user(request.prompt)];
        let attempts = request.attempts.max(1);
        let mut last = String::new();
        let mut tokens = Tokens::default();
        for attempt in 1..=attempts {
            let answer = self
                .send(
                    &system,
                    &messages,
                    None,
                    Some((request.name, request.schema)),
                    on,
                )
                .await?;
            tokens += answer.tokens;
            let problems = match parse_json(&answer.text) {
                Some(value) => {
                    let errors: Vec<String> = validator
                        .iter_errors(&value)
                        .take(MAX_ERRORS)
                        .map(|err| err.to_string())
                        .collect();
                    if errors.is_empty() {
                        return Ok(Structured {
                            value,
                            model: answer.model,
                            attempts: attempt,
                            tokens,
                        });
                    }
                    errors.join("; ")
                }
                None => "the answer is not JSON".to_owned(),
            };
            tracing::info!(attempt, problems = %problems, "model answer did not match the schema");
            last = problems.clone();
            messages.push(Message::assistant(answer.text));
            messages.push(Message::user(format!(
                "Your answer does not match the schema: {problems}. Answer again with the \
                 corrected JSON only."
            )));
        }
        Err(ModelError::Unstructured { attempts, last })
    }

    async fn send(
        &self,
        system: &str,
        messages: &[Message],
        limit: Option<u32>,
        json_schema: Option<(&str, &Value)>,
        on: &mut OnStream<'_>,
    ) -> Result<Answer, ModelError> {
        use tracing::Instrument;
        let span = trace::start(
            self.settings.protocol,
            &self.settings.model,
            &self.settings.url,
        );
        let outcome = self
            .send_untraced(system, messages, limit, json_schema, on)
            .instrument(span.clone())
            .await;
        trace::finish(&span, system, messages, outcome.as_ref());
        outcome
    }

    async fn send_untraced(
        &self,
        system: &str,
        messages: &[Message],
        limit: Option<u32>,
        json_schema: Option<(&str, &Value)>,
        on: &mut OnStream<'_>,
    ) -> Result<Answer, ModelError> {
        loop {
            let mode = self.json_mode.load(Ordering::Relaxed);
            match self
                .send_retrying(system, messages, limit, json_schema, mode, on)
                .await
            {
                // An OpenAI-compatible endpoint that refuses a structured-output format is asked
                // with the next one; the schema stays in the instructions and the check.
                Err(ModelError::Status(400 | 422))
                    if json_schema.is_some()
                        && self.settings.protocol == Protocol::OpenAi
                        && mode < JSON_PROMPT =>
                {
                    tracing::info!(
                        mode,
                        "endpoint refused the structured-output format, asking with the next one"
                    );
                    let _ = self.json_mode.compare_exchange(
                        mode,
                        mode + 1,
                        Ordering::Relaxed,
                        Ordering::Relaxed,
                    );
                }
                other => return other,
            }
        }
    }

    /// One request, asked again while the endpoint is busy or briefly unreachable.
    async fn send_retrying(
        &self,
        system: &str,
        messages: &[Message],
        limit: Option<u32>,
        json_schema: Option<(&str, &Value)>,
        mode: u8,
        on: &mut OnStream<'_>,
    ) -> Result<Answer, ModelError> {
        let mut delay = self.retry_delay;
        let mut retry = 0;
        loop {
            match self
                .send_once(system, messages, limit, json_schema, mode, on)
                .await
            {
                Err(Failure::Transient(_, wait)) if retry < RETRIES => {
                    let wait = wait.unwrap_or(delay).min(MAX_RETRY_AFTER);
                    tracing::info!(
                        retry = retry + 1,
                        wait_ms = wait.as_millis() as u64,
                        "language model busy, asking again"
                    );
                    tokio::time::sleep(wait).await;
                    retry += 1;
                    delay = delay.saturating_mul(2);
                }
                Err(Failure::Transient(error, _) | Failure::Final(error)) => return Err(error),
                Ok(answer) => return Ok(answer),
            }
        }
    }

    async fn send_once(
        &self,
        system: &str,
        messages: &[Message],
        limit: Option<u32>,
        json_schema: Option<(&str, &Value)>,
        mode: u8,
        on: &mut OnStream<'_>,
    ) -> Result<Answer, Failure> {
        let stream = on.is_some();
        if let Some(on) = on.as_deref_mut() {
            on(Streamed::Restart);
        }
        let request = match self.settings.protocol {
            Protocol::Anthropic => {
                self.anthropic_request(system, messages, limit.unwrap_or(MAX_TOKENS), stream)
            }
            Protocol::OpenAi => {
                self.openai_request(system, messages, limit, json_schema, mode, stream)
            }
        };
        let request = if stream {
            request
        } else {
            request.timeout(self.settings.timeout)
        };
        let response = request.send().await.map_err(|err| {
            tracing::warn!(error = %err, "language model unreachable");
            // A refused connection may be a restart; a request that timed out is not tried again.
            if err.is_connect() {
                Failure::Transient(ModelError::Unreachable, None)
            } else {
                Failure::Final(ModelError::Unreachable)
            }
        })?;
        let status = response.status();
        if !status.is_success() {
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.trim().parse::<u64>().ok())
                .map(Duration::from_secs);
            let body = response.text().await.unwrap_or_default();
            let excerpt: String = body.chars().take(300).collect();
            tracing::warn!(status = status.as_u16(), body = %excerpt, "language model refused");
            return Err(if TRANSIENT.contains(&status.as_u16()) {
                Failure::Transient(ModelError::Status(status.as_u16()), retry_after)
            } else {
                Failure::Final(ModelError::Status(status.as_u16()))
            });
        }
        let events = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("text/event-stream"));
        if let (Some(on), true) = (on.as_deref_mut(), events) {
            let answer = self
                .read_stream(response, on)
                .await
                .map_err(Failure::Final)?;
            return Ok(Answer {
                model: answer.model.unwrap_or_else(|| self.settings.model.clone()),
                text: answer.text,
                tokens: answer.tokens,
            });
        }
        let body: Value = response.json().await.map_err(|err| {
            tracing::warn!(error = %err, "language model answered something other than JSON");
            Failure::Final(ModelError::Unreadable)
        })?;
        let answer = match self.settings.protocol {
            Protocol::Anthropic => read_anthropic(&body),
            Protocol::OpenAi => read_openai(&body),
        }
        .map_err(Failure::Final)?;
        // An endpoint that does not stream gave the whole answer at once.
        if let Some(on) = on.as_deref_mut() {
            on(Streamed::Text(&answer.text));
        }
        Ok(Answer {
            model: answer.model.unwrap_or_else(|| self.settings.model.clone()),
            text: answer.text,
            tokens: answer.tokens,
        })
    }

    /// Reads a streamed answer (server-sent events), handing each piece of text to `on`.
    async fn read_stream(
        &self,
        mut response: reqwest::Response,
        on: &mut (dyn FnMut(Streamed<'_>) + Send),
    ) -> Result<Read, ModelError> {
        let mut events = Events::new(self.settings.protocol);
        let mut pending: Vec<u8> = Vec::new();
        loop {
            let chunk = response.chunk().await.map_err(|err| {
                tracing::warn!(error = %err, "language model stream broke off");
                ModelError::Unreachable
            })?;
            let Some(chunk) = chunk else { break };
            pending.extend_from_slice(&chunk);
            while let Some(end) = pending.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = pending.drain(..=end).collect();
                let line = String::from_utf8_lossy(&line);
                if let Some(piece) = events.line(line.trim_end_matches(['\r', '\n']))? {
                    piece.send(on);
                }
            }
            if events.done {
                break;
            }
        }
        if !pending.is_empty() {
            let line = String::from_utf8_lossy(&pending).into_owned();
            if let Some(piece) = events.line(line.trim_end())? {
                piece.send(on);
            }
        }
        read(events.text, events.model.as_deref(), events.tokens)
    }

    fn anthropic_request(
        &self,
        system: &str,
        messages: &[Message],
        max_tokens: u32,
        stream: bool,
    ) -> reqwest::RequestBuilder {
        let mut body = json!({
            "model": self.settings.model,
            "max_tokens": max_tokens,
            "system": system,
            "messages": messages_json(messages, Protocol::Anthropic),
        });
        if stream {
            body["stream"] = json!(true);
        }
        let mut request = self
            .http
            .post(&self.settings.url)
            .header("x-api-key", &self.settings.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION);
        if self.settings.fallbacks {
            body["fallbacks"] = json!("default");
            request = request.header("anthropic-beta", FALLBACK_BETA);
        }
        request.json(&body)
    }

    fn openai_request(
        &self,
        system: &str,
        messages: &[Message],
        limit: Option<u32>,
        json_schema: Option<(&str, &Value)>,
        mode: u8,
        stream: bool,
    ) -> reqwest::RequestBuilder {
        let mut all = vec![json!({ "role": "system", "content": system })];
        all.extend(messages_json(messages, Protocol::OpenAi));
        let mut body = json!({ "model": self.settings.model, "messages": all });
        if stream {
            body["stream"] = json!(true);
        }
        if let Some(limit) = limit {
            body["max_tokens"] = json!(limit);
        }
        // OpenAI-compatible endpoints, Ollama's included, hold the answer to the schema; one that
        // refuses it gets plain JSON output, then the instructions alone.
        match (json_schema, mode) {
            (Some((name, schema)), JSON_SCHEMA) => {
                body["response_format"] = json!({
                    "type": "json_schema",
                    "json_schema": { "name": name, "schema": schema },
                });
            }
            (Some(_), JSON_OBJECT) => body["response_format"] = json!({ "type": "json_object" }),
            _ => {}
        }
        self.http
            .post(&self.settings.url)
            .bearer_auth(&self.settings.api_key)
            .json(&body)
    }
}

/// Why one request failed: worth asking again after a wait (with the endpoint's `Retry-After`),
/// or not.
enum Failure {
    Transient(ModelError, Option<Duration>),
    Final(ModelError),
}

/// The URL requests are posted to: a base URL given without its protocol's path gets it
/// (`http://localhost:11434` → `…/v1/chat/completions`, `https://api.anthropic.com/v1` →
/// `…/v1/messages`); any other path is kept as given.
fn endpoint(mut url: Url, protocol: Protocol) -> String {
    let tail = match protocol {
        Protocol::Anthropic => "messages",
        Protocol::OpenAi => "chat/completions",
    };
    let path = url.path().trim_end_matches('/').to_owned();
    if path.is_empty() {
        url.set_path(&format!("/v1/{tail}"));
    } else if path.ends_with("/v1") {
        url.set_path(&format!("{path}/{tail}"));
    }
    url.to_string()
}

/// The answer without a reasoning model's thinking: `<think>…</think>` blocks (Qwen, DeepSeek R1
/// and others served by Ollama write them in the answer), and an unclosed one at the end.
fn without_thinking(text: &str) -> String {
    let mut rest = text;
    let mut kept = String::with_capacity(text.len());
    loop {
        let Some(start) = rest.find("<think>") else {
            kept.push_str(rest);
            break;
        };
        kept.push_str(&rest[..start]);
        match rest[start..].find("</think>") {
            Some(end) => rest = &rest[start + end + "</think>".len()..],
            None => break,
        }
    }
    kept
}

fn messages_json(messages: &[Message], protocol: Protocol) -> Vec<Value> {
    use base64::Engine as _;
    messages
        .iter()
        .map(|message| {
            if message.images.is_empty() {
                return json!({ "role": message.role.as_str(), "content": message.content });
            }
            // A message with pictures is a list of parts: the pictures, then the text.
            let mut parts: Vec<Value> = message
                .images
                .iter()
                .map(|image| {
                    let data = base64::engine::general_purpose::STANDARD.encode(&image.data);
                    match protocol {
                        Protocol::Anthropic => json!({ "type": "image", "source": {
                            "type": "base64", "media_type": image.media_type, "data": data } }),
                        Protocol::OpenAi => json!({ "type": "image_url", "image_url": {
                            "url": format!("data:{};base64,{data}", image.media_type) } }),
                    }
                })
                .collect();
            parts.push(json!({ "type": "text", "text": message.content }));
            json!({ "role": message.role.as_str(), "content": parts })
        })
        .collect()
}

/// The JSON in an answer: the whole text, or its fenced block, or from its first `{` or `[` to
/// the matching last one, as small models wrap JSON in words.
pub fn parse_json(text: &str) -> Option<Value> {
    let text = text.trim();
    if let Ok(value) = serde_json::from_str(text) {
        return Some(value);
    }
    if let Some(start) = text.find("```") {
        let rest = &text[start + 3..];
        let rest = rest.strip_prefix("json").unwrap_or(rest);
        if let Some(end) = rest.find("```") {
            if let Ok(value) = serde_json::from_str(rest[..end].trim()) {
                return Some(value);
            }
        }
    }
    for (open, close) in [('{', '}'), ('[', ']')] {
        if let (Some(start), Some(end)) = (text.find(open), text.rfind(close)) {
            if start < end {
                if let Ok(value) = serde_json::from_str(&text[start..=end]) {
                    return Some(value);
                }
            }
        }
    }
    None
}

/// A piece of a streamed answer: its text, or the model's thinking.
enum Piece {
    Text(String),
    Thinking(String),
}

impl Piece {
    fn send(&self, on: &mut (dyn FnMut(Streamed<'_>) + Send)) {
        match self {
            Self::Text(text) => on(Streamed::Text(text)),
            Self::Thinking(text) => on(Streamed::Thinking(text)),
        }
    }
}

/// A streamed answer being read, one server-sent event line at a time: OpenAI-compatible
/// `data: {"choices":[{"delta":{"content":…}}]}` lines ending with `data: [DONE]`, or the
/// Messages API's `message_start`, `content_block_delta`, `message_delta` and `message_stop`.
struct Events {
    protocol: Protocol,
    text: String,
    model: Option<String>,
    tokens: Tokens,
    done: bool,
}

impl Events {
    fn new(protocol: Protocol) -> Self {
        Self {
            protocol,
            text: String::new(),
            model: None,
            tokens: Tokens::default(),
            done: false,
        }
    }

    /// Reads one line; returns the text or thinking it adds, if any.
    fn line(&mut self, line: &str) -> Result<Option<Piece>, ModelError> {
        let Some(data) = line.strip_prefix("data:") else {
            return Ok(None);
        };
        let data = data.trim();
        if data == "[DONE]" {
            self.done = true;
            return Ok(None);
        }
        let Ok(event) = serde_json::from_str::<Value>(data) else {
            return Ok(None);
        };
        let piece = match self.protocol {
            Protocol::OpenAi => self.openai(&event)?,
            Protocol::Anthropic => self.anthropic(&event)?,
        };
        Ok(match piece {
            Some(Piece::Text(text)) if !text.is_empty() => {
                self.text.push_str(&text);
                Some(Piece::Text(text))
            }
            Some(Piece::Thinking(text)) if !text.is_empty() => Some(Piece::Thinking(text)),
            _ => None,
        })
    }

    fn openai(&mut self, event: &Value) -> Result<Option<Piece>, ModelError> {
        if let Some(model) = event["model"].as_str() {
            self.model = Some(model.to_owned());
        }
        if event["usage"].is_object() {
            self.tokens = tokens_of(event);
        }
        if event["error"].is_object() {
            return Err(ModelError::Unreadable);
        }
        let choice = &event["choices"][0];
        if choice["finish_reason"] == "content_filter" || choice["delta"]["refusal"].is_string() {
            return Err(ModelError::Declined);
        }
        let delta = &choice["delta"];
        if let Some(text) = delta["content"].as_str().filter(|text| !text.is_empty()) {
            return Ok(Some(Piece::Text(text.to_owned())));
        }
        // Ollama and vLLM send a reasoning model's thinking apart, under one name or the other.
        Ok(["reasoning", "reasoning_content"]
            .iter()
            .find_map(|key| delta[*key].as_str())
            .map(|text| Piece::Thinking(text.to_owned())))
    }

    fn anthropic(&mut self, event: &Value) -> Result<Option<Piece>, ModelError> {
        match event["type"].as_str() {
            Some("message_start") => {
                let message = &event["message"];
                self.model = message["model"].as_str().map(str::to_owned);
                self.tokens.input = message["usage"]["input_tokens"].as_u64().unwrap_or(0);
                Ok(None)
            }
            Some("content_block_delta") if event["delta"]["type"] == "text_delta" => Ok(event
                ["delta"]["text"]
                .as_str()
                .map(|text| Piece::Text(text.to_owned()))),
            Some("content_block_delta") if event["delta"]["type"] == "thinking_delta" => Ok(event
                ["delta"]["thinking"]
                .as_str()
                .map(|text| Piece::Thinking(text.to_owned()))),
            Some("message_delta") => {
                if event["delta"]["stop_reason"] == "refusal" {
                    return Err(ModelError::Declined);
                }
                if let Some(output) = event["usage"]["output_tokens"].as_u64() {
                    self.tokens.output = output;
                }
                Ok(None)
            }
            Some("message_stop") => {
                self.done = true;
                Ok(None)
            }
            Some("error") => Err(ModelError::Unreadable),
            _ => Ok(None),
        }
    }
}

/// The thinking a reasoning model has written so far in its answer, between `<think>` and
/// `</think>` (Qwen, DeepSeek R1 and others when the endpoint does not send it apart), or `None`
/// when the answer does not start with it. Whether it is finished is the second value.
pub fn streamed_thinking(written: &str) -> Option<(&str, bool)> {
    let rest = written.trim_start().strip_prefix("<think>")?;
    Some(match rest.find("</think>") {
        Some(end) => (&rest[..end], true),
        // A tag cut in the middle is left for the next piece.
        None => {
            let cut = (1.."</think>".len())
                .rev()
                .find(|n| rest.ends_with(&"</think>"[..*n]))
                .unwrap_or(0);
            (&rest[..rest.len() - cut], false)
        }
    })
}

/// A top-level string field of the JSON object a model has written so far, as far as it goes:
/// the text a person can read while the rest is still coming. A reasoning model's thinking and
/// anything before the object (words, a Markdown fence) are skipped; an escape cut in the middle
/// is left for the next piece.
pub fn streamed_field(written: &str, field: &str) -> Option<String> {
    let written = without_thinking(written);
    let start = written.find('{')?;
    let mut chars = written[start + 1..].chars().peekable();
    let mut depth = 1usize;
    let mut expecting_key = true;
    loop {
        let c = chars.next()?;
        match c {
            '"' => {
                let (value, closed) = read_string(&mut chars);
                if depth == 1 && expecting_key {
                    if !closed {
                        return None;
                    }
                    // Skip to the value.
                    while chars.peek().is_some_and(|c| c.is_whitespace() || *c == ':') {
                        chars.next();
                    }
                    if value == field {
                        if chars.peek() != Some(&'"') {
                            return None;
                        }
                        chars.next();
                        return Some(read_string(&mut chars).0);
                    }
                    expecting_key = false;
                } else if !closed {
                    return None;
                }
            }
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return None;
                }
            }
            ',' if depth == 1 => expecting_key = true,
            _ => {}
        }
    }
}

/// A JSON string after its opening quote: what it holds so far, and whether it closed.
fn read_string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> (String, bool) {
    let mut value = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return (value, true),
            '\\' => match chars.next() {
                Some('n') => value.push('\n'),
                Some('t') => value.push('\t'),
                Some('r') => value.push('\r'),
                Some('b') => value.push('\u{8}'),
                Some('f') => value.push('\u{c}'),
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if hex.len() < 4 {
                        return (value, false);
                    }
                    match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        Some(decoded) => value.push(decoded),
                        // Half of a surrogate pair: the pair is read when it is whole.
                        None => {
                            if chars.peek() == Some(&'\\') {
                                chars.next();
                                if chars.next() != Some('u') {
                                    return (value, false);
                                }
                                let low: String = chars.by_ref().take(4).collect();
                                let pair = u32::from_str_radix(&hex, 16)
                                    .ok()
                                    .zip(u32::from_str_radix(&low, 16).ok());
                                match pair.and_then(|(high, low)| {
                                    char::from_u32(
                                        0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00),
                                    )
                                }) {
                                    Some(decoded) => value.push(decoded),
                                    None => return (value, false),
                                }
                            } else {
                                return (value, false);
                            }
                        }
                    }
                }
                Some(other) => value.push(other),
                None => return (value, false),
            },
            other => value.push(other),
        }
    }
    (value, false)
}

struct Read {
    text: String,
    model: Option<String>,
    tokens: Tokens,
}

/// The token counts an endpoint reports: `input_tokens`/`output_tokens` (Messages API) or
/// `prompt_tokens`/`completion_tokens` (OpenAI-compatible, Ollama included).
fn tokens_of(body: &Value) -> Tokens {
    let usage = &body["usage"];
    let count = |keys: [&str; 2]| {
        keys.iter()
            .find_map(|key| usage[*key].as_u64())
            .unwrap_or(0)
    };
    Tokens {
        input: count(["input_tokens", "prompt_tokens"]),
        output: count(["output_tokens", "completion_tokens"]),
    }
}

fn read_anthropic(body: &Value) -> Result<Read, ModelError> {
    if body["stop_reason"] == "refusal" {
        return Err(ModelError::Declined);
    }
    let text = body["content"]
        .as_array()
        .ok_or(ModelError::Unreadable)?
        .iter()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    read(text, body["model"].as_str(), tokens_of(body))
}

fn read_openai(body: &Value) -> Result<Read, ModelError> {
    let choice = &body["choices"][0];
    if choice["finish_reason"] == "content_filter"
        || choice["message"]["refusal"].as_str().is_some()
    {
        return Err(ModelError::Declined);
    }
    let text = choice["message"]["content"]
        .as_str()
        .ok_or(ModelError::Unreadable)?;
    read(text.to_owned(), body["model"].as_str(), tokens_of(body))
}

fn read(text: String, model: Option<&str>, tokens: Tokens) -> Result<Read, ModelError> {
    let text = without_thinking(&text).trim().to_owned();
    if text.is_empty() {
        return Err(ModelError::Unreadable);
    }
    Ok(Read {
        text,
        model: model.map(str::to_owned),
        tokens,
    })
}

#[cfg(test)]
mod tests;
