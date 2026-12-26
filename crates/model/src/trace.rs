//! Each model call as an OpenTelemetry GenAI span (DNK-124, ADR-015): `chat {model}`, a client
//! span with the provider, the models asked and answered, the tokens, the finish and the error
//! type, after the OpenTelemetry semantic conventions for generative AI. Studio exports spans when
//! `DONKA_OTEL_ENABLED` is set, to any OTLP backend (Langfuse, Arize Phoenix, OpenObserve…).
//!
//! The prompts and the answers quote the bank's documents and decisions, so they are left out
//! unless the installation asks (`DONKA_MODEL_TRACE_CONTENT=true`): then the system
//! instructions, the messages and the answer go on the span as the conventions' JSON attributes.

use crate::{Message, Protocol};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::field::Empty;

static CONTENT: AtomicBool = AtomicBool::new(false);

/// Whether the prompts and answers go on the spans (`DONKA_MODEL_TRACE_CONTENT`). Off by default.
pub fn record_content(on: bool) {
    CONTENT.store(on, Ordering::Relaxed);
}

/// Whether they do now.
pub fn content_recorded() -> bool {
    CONTENT.load(Ordering::Relaxed)
}

fn provider(protocol: Protocol) -> &'static str {
    match protocol {
        Protocol::Anthropic => "anthropic",
        // The conventions name the provider; an OpenAI-compatible endpoint (Ollama, vLLM…) is
        // known only by its protocol.
        Protocol::OpenAi => "openai",
    }
}

/// The span of one call, its outcome fields empty until [`finish`].
pub(crate) fn start(protocol: Protocol, model: &str, url: &str) -> tracing::Span {
    let address = reqwest::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default();
    let span = tracing::info_span!(
        "gen_ai.chat",
        otel.name = %format!("chat {model}"),
        otel.kind = "client",
        otel.status_code = Empty,
        gen_ai.operation.name = "chat",
        gen_ai.provider.name = provider(protocol),
        gen_ai.request.model = %model,
        gen_ai.response.model = Empty,
        gen_ai.usage.input_tokens = Empty,
        gen_ai.usage.output_tokens = Empty,
        gen_ai.response.finish_reasons = Empty,
        "error.type" = Empty,
        server.address = %address,
        gen_ai.system_instructions = Empty,
        gen_ai.input.messages = Empty,
        gen_ai.output.messages = Empty,
    );
    span
}

/// Records how the call ended, and the text when the installation asks. The text goes on the span
/// only now, once nothing more is logged inside it: a log line carries its span's fields, and the
/// text is for the traces alone.
pub(crate) fn finish(
    span: &tracing::Span,
    system: &str,
    messages: &[Message],
    outcome: Result<&crate::Answer, &crate::ModelError>,
) {
    if content_recorded() {
        let input: Vec<_> = messages
            .iter()
            .map(|m| json!({ "role": m.role.as_str(), "parts": [{ "type": "text", "content": m.content }] }))
            .collect();
        span.record(
            "gen_ai.system_instructions",
            json!([{ "type": "text", "content": system }]).to_string(),
        );
        span.record("gen_ai.input.messages", json!(input).to_string());
    }
    match outcome {
        Ok(answer) => {
            span.record("gen_ai.response.model", answer.model.as_str());
            // As signed integers: an unsigned one reaches the exporters as text.
            span.record("gen_ai.usage.input_tokens", count(answer.tokens.input));
            span.record("gen_ai.usage.output_tokens", count(answer.tokens.output));
            span.record("gen_ai.response.finish_reasons", r#"["stop"]"#);
            if content_recorded() {
                span.record(
                    "gen_ai.output.messages",
                    json!([{
                        "role": "assistant",
                        "parts": [{ "type": "text", "content": answer.text }],
                        "finish_reason": "stop"
                    }])
                    .to_string(),
                );
            }
        }
        Err(error) => {
            span.record("otel.status_code", "error");
            span.record("error.type", error_type(error));
        }
    }
}

fn count(tokens: impl TryInto<i64>) -> i64 {
    tokens.try_into().unwrap_or(i64::MAX)
}

/// A low-cardinality name for what went wrong, as `error.type` asks.
pub(crate) fn error_type(error: &crate::ModelError) -> String {
    use crate::ModelError;
    match error {
        ModelError::Status(status) => status.to_string(),
        ModelError::Unreachable => "unreachable".into(),
        ModelError::Unreadable => "unreadable".into(),
        ModelError::Declined => "declined".into(),
        ModelError::Unstructured { .. } => "unstructured".into(),
        ModelError::InvalidSchema(_) => "invalid_schema".into(),
    }
}

#[cfg(test)]
mod tests;
