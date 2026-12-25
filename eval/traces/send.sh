#!/usr/bin/env bash
# Sends the model calls of one measure to each backend of the traces check (DNK-124), as an
# installation would configure it: the OTLP traces endpoint and, where the backend asks, its
# authorization header. MODEL names the calls; the fake endpoint answers on port 8099.
set -euo pipefail
admin=${ADMIN:-target/debug/donka-admin}
basic() { printf 'Basic%%20%s' "$(printf '%s' "$1" | base64 -w0)"; }
measure() {
  DONKA_EXPLAIN_URL=http://127.0.0.1:8099/v1 DONKA_EXPLAIN_API=openai DONKA_EXPLAIN_API_KEY=fake \
    DONKA_EXPLAIN_MODEL="$MODEL" DONKA_AUTHORING_ATTEMPTS=1 DONKA_OTEL_ENABLED=true \
    OTEL_EXPORTER_OTLP_TRACES_ENDPOINT="$1" OTEL_EXPORTER_OTLP_TRACES_HEADERS="${2:-}" \
    "$admin" authoring-eval >/dev/null
}
measure http://127.0.0.1:3000/api/public/otel/v1/traces \
  "Authorization=$(basic pk-lf-traces-check:sk-lf-traces-check)"
measure http://127.0.0.1:6006/v1/traces
measure http://127.0.0.1:5080/api/default/v1/traces \
  "Authorization=$(basic 'ci@donka.local:Complexpass#123')"
