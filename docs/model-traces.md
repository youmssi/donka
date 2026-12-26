# Following the model calls

[Français](model-traces.fr.md)

Every call Studio makes to its language model (the assistant, the explanations, the document
reader's vision model, `donka-admin authoring-eval`), streamed answers included, is an OpenTelemetry span that follows the
[semantic conventions for generative AI](https://opentelemetry.io/docs/specs/semconv/gen-ai/)
(DNK-124, [ADR-015](adr/015-authoring-pipeline-and-tooling.md)). Donka bundles no observability
stack: point Studio at the one you run, and it shows each call with its model, tokens, time and
outcome.

## What a span holds

A client span named `chat <model>` with:

| Attribute | Value |
| --- | --- |
| `gen_ai.operation.name` | `chat` |
| `gen_ai.provider.name` | `anthropic`, or `openai` for any OpenAI-compatible endpoint (Ollama, vLLM…) |
| `gen_ai.request.model`, `gen_ai.response.model` | the model asked for, and the one that answered |
| `gen_ai.usage.input_tokens`, `gen_ai.usage.output_tokens` | the tokens the endpoint counted |
| `gen_ai.response.finish_reasons` | `["stop"]` |
| `error.type` | on a failed call: the HTTP status, or `unreachable`, `unreadable`, `declined`, `unstructured`, `invalid_schema` |
| `server.address` | the endpoint's host |

The prompts and the answers quote the bank's documents and decisions, so **they are never on the
span** unless the installation sets `DONKA_MODEL_TRACE_CONTENT=true`. Then the span also carries
`gen_ai.system_instructions`, `gen_ai.input.messages` and `gen_ai.output.messages`, and Studio
says so at start. They go on the traces only, never in the logs.

## Turning it on

```bash
DONKA_OTEL_ENABLED=true
OTEL_EXPORTER_OTLP_TRACES_ENDPOINT=<the backend's traces endpoint>
OTEL_EXPORTER_OTLP_TRACES_HEADERS=<its header, if it asks for one>
```

Studio exports over OTLP HTTP. A space in a header's value is written `%20`. The same variables
make `donka-admin authoring-eval` export each call of a measure, under the service `donka-admin`.

## Langfuse

Langfuse 3.22 and later, self-hosted or Langfuse Cloud. Each call shows as a generation, with its
model and token usage.

```bash
OTEL_EXPORTER_OTLP_TRACES_ENDPOINT=https://cloud.langfuse.com/api/public/otel/v1/traces
# Self-hosted: http://<langfuse>:3000/api/public/otel/v1/traces
OTEL_EXPORTER_OTLP_TRACES_HEADERS=Authorization=Basic%20<base64 of public-key:secret-key>
```

The keys are the project's (Settings, API keys). `printf 'pk-lf-…:sk-lf-…' | base64 -w0` gives the
value after `Basic%20`.

## Arize Phoenix

Phoenix 15.10 and later reads the conventions directly: each call shows as an LLM span with its
model and token counts.

```bash
OTEL_EXPORTER_OTLP_TRACES_ENDPOINT=http://<phoenix>:6006/v1/traces
# With authentication on (the default since Phoenix 23):
OTEL_EXPORTER_OTLP_TRACES_HEADERS=Authorization=Bearer%20<a Phoenix API key>
```

## OpenObserve

OpenObserve reads the conventions and counts the tokens of each call.

```bash
OTEL_EXPORTER_OTLP_TRACES_ENDPOINT=http://<openobserve>:5080/api/<organisation>/v1/traces
# OpenObserve Cloud: https://api.openobserve.ai/api/<organisation>/v1/traces
OTEL_EXPORTER_OTLP_TRACES_HEADERS=Authorization=Basic%20<base64 of email:password or token>
```

## How this is checked

The **Model traces** workflow (`.github/workflows/model-traces.yml`) runs Langfuse 4.105, Arize
Phoenix 23.3 and OpenObserve 1.3, sends the calls of a measure to each against a fake endpoint
([`eval/traces`](../eval/traces)), and reads them back through each backend's API: a model call
with its model and its tokens, and no prompt. It runs on every change to the model client or the
telemetry, and every Monday. The first run, on 25 December 2026, gave:

- Langfuse: a generation of the model, 1200 tokens in and 400 out, no text
- Arize Phoenix: an LLM span of the model, 1200 tokens in and 400 out, no text
- OpenObserve: a span of the model, 1200 tokens in and 400 out, no text

To try it on your machine, with Docker:

```bash
docker compose -f eval/traces/langfuse.compose.yml -p langfuse up -d
docker run -d -p 6006:6006 -e PHOENIX_ENABLE_AUTH=false arizephoenix/phoenix:version-23.3.0
docker run -d -p 5080:5080 -e ZO_ROOT_USER_EMAIL=ci@donka.local \
  -e 'ZO_ROOT_USER_PASSWORD=Complexpass#123' openobserve/openobserve:v1.3.0
cargo build -p donka-app --bin donka-admin
python3 eval/traces/fake-model.py 8099 crates/authoring/tests/recorded/credit-good.json &
MODEL=traces-check eval/traces/send.sh && python3 eval/traces/check.py traces-check
```

Langfuse at <http://localhost:3000> (ci@donka.local, `traces-check-password`), Phoenix at
<http://localhost:6006> and OpenObserve at <http://localhost:5080> then show the calls.
