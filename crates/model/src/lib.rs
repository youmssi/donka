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

use reqwest::Url;
use serde_json::{json, Value};
use std::str::FromStr;
use std::time::Duration;

/// Room for the model's reasoning and its answer, on the Messages API (which requires a limit).
pub const MAX_TOKENS: u32 = 16_000;
/// How many times a structured answer is asked for before giving up, unless the caller says.
pub const DEFAULT_ATTEMPTS: u32 = 3;
pub const ANTHROPIC_VERSION: &str = "2023-06-01";
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// The most of a schema error list sent back to the model.
const MAX_ERRORS: usize = 10;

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
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: content.into(),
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

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    settings: Settings,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl Client {
    pub fn new(settings: Settings) -> Result<Self, String> {
        let url = Url::parse(&settings.url).map_err(|err| err.to_string())?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err("must start with http:// or https://".into());
        }
        if settings.model.trim().is_empty() {
            return Err("names no model".into());
        }
        let http = reqwest::Client::builder()
            .timeout(settings.timeout)
            .build()
            .map_err(|err| err.to_string())?;
        Ok(Self { http, settings })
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
        self.send(system, &[Message::user(prompt)], limit, None)
            .await
    }

    /// Asks for JSON matching `request.schema`. An answer that is not JSON, or does not match,
    /// goes back to the model with what is wrong, up to `request.attempts` requests in all.
    pub async fn ask_json(&self, request: &JsonRequest<'_>) -> Result<Structured, ModelError> {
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
    ) -> Result<Answer, ModelError> {
        let request = match self.settings.protocol {
            Protocol::Anthropic => {
                self.anthropic_request(system, messages, limit.unwrap_or(MAX_TOKENS))
            }
            Protocol::OpenAi => self.openai_request(system, messages, limit, json_schema),
        };
        let response = request.send().await.map_err(|err| {
            tracing::warn!(error = %err, "language model unreachable");
            ModelError::Unreachable
        })?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            let excerpt: String = body.chars().take(300).collect();
            tracing::warn!(status = status.as_u16(), body = %excerpt, "language model refused");
            return Err(ModelError::Status(status.as_u16()));
        }
        let body: Value = response.json().await.map_err(|err| {
            tracing::warn!(error = %err, "language model answered something other than JSON");
            ModelError::Unreadable
        })?;
        let answer = match self.settings.protocol {
            Protocol::Anthropic => read_anthropic(&body),
            Protocol::OpenAi => read_openai(&body),
        }?;
        Ok(Answer {
            model: answer.model.unwrap_or_else(|| self.settings.model.clone()),
            text: answer.text,
            tokens: answer.tokens,
        })
    }

    fn anthropic_request(
        &self,
        system: &str,
        messages: &[Message],
        max_tokens: u32,
    ) -> reqwest::RequestBuilder {
        let mut body = json!({
            "model": self.settings.model,
            "max_tokens": max_tokens,
            "system": system,
            "messages": messages_json(messages),
        });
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
    ) -> reqwest::RequestBuilder {
        let mut all = vec![json!({ "role": "system", "content": system })];
        all.extend(messages_json(messages));
        let mut body = json!({ "model": self.settings.model, "messages": all });
        if let Some(limit) = limit {
            body["max_tokens"] = json!(limit);
        }
        // OpenAI-compatible endpoints, Ollama's included, hold the answer to the schema.
        if let Some((name, schema)) = json_schema {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": { "name": name, "schema": schema },
            });
        }
        self.http
            .post(&self.settings.url)
            .bearer_auth(&self.settings.api_key)
            .json(&body)
    }
}

fn messages_json(messages: &[Message]) -> Vec<Value> {
    messages
        .iter()
        .map(|message| json!({ "role": message.role.as_str(), "content": message.content }))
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
    let text = text.trim().to_owned();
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
