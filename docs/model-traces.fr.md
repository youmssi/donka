# Suivre les appels au modèle

[English](model-traces.md)

Chaque appel de Studio à son modèle de langage (l'assistant, les explications, le modèle de vision
du lecteur de documents, `donka-admin authoring-eval`), réponses en flux comprises, est un span OpenTelemetry qui suit les
[conventions sémantiques pour l'IA générative](https://opentelemetry.io/docs/specs/semconv/gen-ai/)
(DNK-124, [ADR-015](adr/015-authoring-pipeline-and-tooling.md)). Donka n'embarque aucun outil
d'observabilité : on indique à Studio celui qu'on utilise, et il y montre chaque appel avec son
modèle, ses jetons, sa durée et son issue.

## Ce que contient un span

Un span client nommé `chat <modèle>`, avec :

| Attribut | Valeur |
| --- | --- |
| `gen_ai.operation.name` | `chat` |
| `gen_ai.provider.name` | `anthropic`, ou `openai` pour tout point d'accès compatible OpenAI (Ollama, vLLM…) |
| `gen_ai.request.model`, `gen_ai.response.model` | le modèle demandé, et celui qui a répondu |
| `gen_ai.usage.input_tokens`, `gen_ai.usage.output_tokens` | les jetons comptés par le point d'accès |
| `gen_ai.response.finish_reasons` | `["stop"]` |
| `error.type` | pour un appel en échec : le statut HTTP, ou `unreachable`, `unreadable`, `declined`, `unstructured`, `invalid_schema` |
| `server.address` | l'hôte du point d'accès |

Les consignes et les réponses citent les documents et les décisions de la banque : **elles ne
sont jamais sur le span**, sauf si l'installation règle `DONKA_MODEL_TRACE_CONTENT=true`. Le span
porte alors aussi `gen_ai.system_instructions`, `gen_ai.input.messages` et
`gen_ai.output.messages`, et Studio le signale au démarrage. Elles vont dans les traces
seulement, jamais dans les journaux.

## L'activer

```bash
DONKA_OTEL_ENABLED=true
OTEL_EXPORTER_OTLP_TRACES_ENDPOINT=<le point d'accès traces de l'outil>
OTEL_EXPORTER_OTLP_TRACES_HEADERS=<son en-tête, s'il en demande un>
```

Studio exporte en OTLP HTTP. Une espace dans la valeur d'un en-tête s'écrit `%20`. Les mêmes
variables font exporter par `donka-admin authoring-eval` chaque appel d'une mesure, sous le
service `donka-admin`.

## Langfuse

Langfuse 3.22 ou plus récent, auto-hébergé ou Langfuse Cloud. Chaque appel apparaît comme une
génération, avec son modèle et ses jetons.

```bash
OTEL_EXPORTER_OTLP_TRACES_ENDPOINT=https://cloud.langfuse.com/api/public/otel/v1/traces
# Auto-hébergé : http://<langfuse>:3000/api/public/otel/v1/traces
OTEL_EXPORTER_OTLP_TRACES_HEADERS=Authorization=Basic%20<base64 de clé-publique:clé-secrète>
```

Les clés sont celles du projet (Settings, API keys). `printf 'pk-lf-…:sk-lf-…' | base64 -w0`
donne la valeur qui suit `Basic%20`.

## Arize Phoenix

Phoenix 15.10 ou plus récent lit directement les conventions : chaque appel apparaît comme un
span LLM avec son modèle et ses jetons.

```bash
OTEL_EXPORTER_OTLP_TRACES_ENDPOINT=http://<phoenix>:6006/v1/traces
# Avec l'authentification (active par défaut depuis Phoenix 23) :
OTEL_EXPORTER_OTLP_TRACES_HEADERS=Authorization=Bearer%20<une clé d'API Phoenix>
```

## OpenObserve

OpenObserve lit les conventions et compte les jetons de chaque appel.

```bash
OTEL_EXPORTER_OTLP_TRACES_ENDPOINT=http://<openobserve>:5080/api/<organisation>/v1/traces
# OpenObserve Cloud : https://api.openobserve.ai/api/<organisation>/v1/traces
OTEL_EXPORTER_OTLP_TRACES_HEADERS=Authorization=Basic%20<base64 de e-mail:mot-de-passe ou jeton>
```

## Comment c'est vérifié

Le workflow **Model traces** (`.github/workflows/model-traces.yml`) lance Langfuse 4.105, Arize
Phoenix 23.3 et OpenObserve 1.3, envoie à chacun les appels d'une mesure faite contre un faux
point d'accès ([`eval/traces`](../eval/traces)), puis les relit par l'API de chaque outil : un
appel au modèle avec son modèle et ses jetons, et aucune consigne. Il tourne à chaque changement du
client de modèle ou de la télémétrie, et chaque lundi. Le premier passage, le 25 décembre 2026, a
donné :

- Langfuse : une génération du modèle, 1200 jetons en entrée et 400 en sortie, sans texte
- Arize Phoenix : un span LLM du modèle, 1200 jetons en entrée et 400 en sortie, sans texte
- OpenObserve : un span du modèle, 1200 jetons en entrée et 400 en sortie, sans texte

Pour l'essayer sur sa machine, avec Docker :

```bash
docker compose -f eval/traces/langfuse.compose.yml -p langfuse up -d
docker run -d -p 6006:6006 -e PHOENIX_ENABLE_AUTH=false arizephoenix/phoenix:version-23.3.0
docker run -d -p 5080:5080 -e ZO_ROOT_USER_EMAIL=ci@donka.local \
  -e 'ZO_ROOT_USER_PASSWORD=Complexpass#123' openobserve/openobserve:v1.3.0
cargo build -p donka-app --bin donka-admin
python3 eval/traces/fake-model.py 8099 crates/authoring/tests/recorded/credit-good.json &
MODEL=traces-check eval/traces/send.sh && python3 eval/traces/check.py traces-check
```

Langfuse sur <http://localhost:3000> (ci@donka.local, `traces-check-password`), Phoenix sur
<http://localhost:6006> et OpenObserve sur <http://localhost:5080> montrent alors les appels.
