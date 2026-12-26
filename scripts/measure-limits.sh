#!/usr/bin/env bash
# What limits Studio and the Runtime today (DNK-117), measured on the demo installation that
# `DONKA_INSTALL_DIR=<dir> scripts/check-install.sh <studio> <runtime> demo` left running, after
# scripts/check-performance.sh imported every pack:
#
#   scripts/measure-limits.sh <installation folder>
#
# 1. Image size of Studio and the Runtime, as pulled.
# 2. Memory of Studio, the Runtime and PostgreSQL as the performance check left them, at rest after
#    a restart, then the most each used during 15 s at the target rate (docs/performance.json) on
#    kyc-risk-rating's entry decision.
# 3. Start time: from `docker compose start` to the service answering /ready, for each (measured
#    between the memory the performance check left and the memory at rest).
# 4. The largest decision: a decision table of 1,000, 10,000, 50,000 and 100,000 rules whose
#    input matches only the last rule (the worst case for a first-hit table). For each: the size
#    of what Studio saves, Studio's simulator answering one request, the time from deploying its
#    release to the Runtime serving it, the Runtime's p95 and p99 at 20 decisions a second, and
#    the Runtime's memory once it holds it. A size Studio refuses (16 MB request bodies) or the
#    Runtime cannot serve is reported as such, and the larger sizes are not tried.
#
# The results go to limits.json (or $DONKA_LIMITS_OUT); docs/limits.md publishes them with the
# method. Nothing here fails on a figure: it measures. Needs Docker with Compose, curl, jq, bc.
set -euo pipefail

dir="${1:?usage: scripts/measure-limits.sh <installation folder>}"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="${DONKA_LIMITS_OUT:-$root/limits.json}"
targets="$root/docs/performance.json"
STUDIO_URL=http://localhost:8080
RUNTIME_URL=http://localhost:8090
API="$STUDIO_URL/api/v1"
PASSWORD="installation check passphrase"
JAR="$(mktemp)"
work="$(mktemp -d)"
chmod 755 "$work"
SIZES=(1000 10000 50000 100000)

fail() {
  echo "measure-limits: $*" >&2
  exit 1
}
cleanup() { rm -rf "$JAR" "$work"; }
trap cleanup EXIT
studio() {
  curl -sS --fail-with-body -b "$JAR" -c "$JAR" -H 'x-donka-csrf: 1' \
    -H 'content-type: application/json' -X "$1" "$API$2" ${3:+--data "$3"}
}
# studio_file METHOD PATH FILE: the same, with the body read from a file.
studio_file() {
  curl -sS --fail-with-body -b "$JAR" -c "$JAR" -H 'x-donka-csrf: 1' \
    -H 'content-type: application/json' -X "$1" "$API$2" --data-binary "@$3"
}
# mib <service>: the memory a running service uses now, in MiB.
mib() {
  docker stats --no-stream --format '{{.MemUsage}}' "$(docker compose ps -q "$1")" \
    | awk '{ v = $1; n = v + 0; u = v; sub(/^[0-9.]+/, "", u);
             if (u == "KiB" || u == "kB") n /= 1024; else if (u == "GiB" || u == "GB") n *= 1024;
             else if (u == "B") n /= 1048576; printf "%.1f\n", n }'
}
# ready_after <service> <url>: seconds from starting a stopped service to its answer on <url>.
ready_after() {
  docker compose stop "$1" >/dev/null 2>&1
  local started
  started=$(date +%s.%N)
  docker compose start "$1" >/dev/null 2>&1
  for _ in $(seq 1 1200); do
    if curl -sf "$2" >/dev/null; then
      echo "$(date +%s.%N) - $started" | bc | xargs printf '%.2f\n'
      return 0
    fi
    sleep 0.1
  done
  fail "$1 did not answer $2 within two minutes of starting"
}

cd "$dir"
registry="$(grep '^DONKA_REGISTRY=' .env | cut -d= -f2- || true)"
registry="${registry:-ghcr.io/youmssi}"
studio_image="$registry/donka-studio:$(grep '^DONKA_VERSION=' .env | cut -d= -f2-)"
runtime_image="$registry/donka-runtime:$(grep '^DONKA_RUNTIME_VERSION=' .env | cut -d= -f2-)"
rate=$(jq -r .targets.runtime.rate "$targets")
# load <project> <decision> <token> <inputs file> <rate> <seconds>: donka-admin's load report.
load() {
  docker run --rm --network host -v "$work:/work:ro" -e DONKA_RUNTIME_TOKEN="$3" \
    "$studio_image" donka-admin load-test --url "$RUNTIME_URL/api/projects/$1/evaluate/$2" \
    --inputs "/work/$4" --rate "$5" --seconds "$6" --warmup 2
}

studio POST /auth/sign-in "{\"email\": \"admin@donka.local\", \"password\": \"$PASSWORD\"}" >/dev/null

# 1. Images.
# The size the local store reports for the image, as `docker image ls` shows it, and its id.
image_json() {
  local id size
  id=$(docker image inspect -f '{{.Id}}' "$1")
  size=$(docker image inspect -f '{{.Size}}' "$1")
  jq -n --arg image "$1" --arg id "$id" --argjson bytes "$size" \
    --arg listed "$(docker image ls --format '{{.Size}}' "$1" | head -1)" \
    '{image: $image, id: $id, megabytes: (($bytes / 1000000) * 10 | round / 10), listed: $listed}'
}
results=$(jq -n --arg m "$(jq -r .machine "$targets")" \
  --argjson s "$(image_json "$studio_image")" --argjson r "$(image_json "$runtime_image")" \
  '{machine: $m, measured: (now | todate), images: {studio: $s, runtime: $r}}')
echo "measure-limits: images $(jq -c .images <<<"$results")"

# 2. Memory as the performance check left it (what a busy Runtime keeps), then the start times
#    (each service stopped and started), then memory at rest after that start, then under load.
held=$(jq -n --argjson a "$(mib app)" --argjson r "$(mib runtime)" --argjson p "$(mib postgres)" \
  '{studio: $a, runtime: $r, postgres: $p}')
# Whether that memory is given back once the load has stopped: the same services a minute later.
sleep 60
held_later=$(jq -n --argjson a "$(mib app)" --argjson r "$(mib runtime)" --argjson p "$(mib postgres)" \
  '{studio: $a, runtime: $r, postgres: $p}')
runtime_start=$(ready_after runtime "$RUNTIME_URL/ready")
studio_start=$(ready_after app "$API/ready")
results=$(jq --argjson r "$runtime_start" --argjson s "$studio_start" \
  '.startSeconds = {runtime: $r, studio: $s}' <<<"$results")
echo "measure-limits: start $(jq -c .startSeconds <<<"$results")"
studio POST /auth/sign-in "{\"email\": \"admin@donka.local\", \"password\": \"$PASSWORD\"}" >/dev/null
# The Runtime loads every release on staging before it is ready; give it the same time Studio's
# first requests take.
sleep 10
rest=$(jq -n --argjson a "$(mib app)" --argjson r "$(mib runtime)" --argjson p "$(mib postgres)" \
  '{studio: $a, runtime: $r, postgres: $p}')
pack=kyc-risk-rating
entry=$(jq -r .entry "$root/packs/$pack/pack.json")
project=$(studio GET "/projects/by-key/$pack" | jq -r .id)
token=$(studio POST "/projects/$project/environments/staging/tokens" '{"name": "limits"}' | jq -r .token)
jq --arg d "$entry" '[.[] | select(.decision == $d) | .input]' "$root/packs/$pack/scenarios.json" \
  > "$work/load.json"
# The restarted Runtime answers this decision before the load starts.
for _ in $(seq 1 120); do
  curl -sf -X POST "$RUNTIME_URL/api/projects/$pack/evaluate/$entry" -H "X-Access-Token: $token" \
    -H 'content-type: application/json' --data "$(jq -c '{context: .[0]}' "$work/load.json")" \
    >/dev/null && break
  sleep 1
done
load "$pack" "$entry" "$token" load.json "$rate" 15 > "$work/under-load.json" &
loader=$!
peak_app=0 peak_runtime=0 peak_postgres=0
while kill -0 "$loader" 2>/dev/null; do
  peak_app=$(echo "a=$(mib app); if (a > $peak_app) a else $peak_app" | bc)
  peak_runtime=$(echo "a=$(mib runtime); if (a > $peak_runtime) a else $peak_runtime" | bc)
  peak_postgres=$(echo "a=$(mib postgres); if (a > $peak_postgres) a else $peak_postgres" | bc)
done
wait "$loader"
results=$(jq --argjson held "$held" --argjson later "$held_later" --argjson rest "$rest" --argjson a "$peak_app" --argjson r "$peak_runtime" \
  --argjson p "$peak_postgres" --argjson rate "$rate" --slurpfile run "$work/under-load.json" \
  '.memoryMiB = {afterPerformanceCheck: $held, aMinuteLater: $later, atRest: $rest, underLoad: {rate: $rate, seconds: 15, studio: $a, runtime: $r, postgres: $p, errors: $run[0].errors}}' \
  <<<"$results")
echo "measure-limits: memory $(jq -c .memoryMiB <<<"$results")"


# 4. The largest decision.
# table <rules>: a graph with one first-hit table of <rules> rules over `score`.
table() {
  jq -n --argjson n "$1" '{
    nodes: [
      {id: "in", type: "inputNode", name: "Request", position: {x: 0, y: 0}},
      {id: "bands", type: "decisionTableNode", name: "Bands", position: {x: 250, y: 0},
       content: {hitPolicy: "first", inputs: [{id: "i", name: "Score", field: "score"}],
                 outputs: [{id: "o", name: "Band", field: "band"}],
                 rules: [range(0; $n) | {_id: "r\(.)", i: "[\(.)..\(. + 1))", o: "\"b\(.)\""}]}},
      {id: "out", type: "outputNode", name: "Response", position: {x: 500, y: 0}}
    ],
    edges: [
      {id: "a", sourceId: "in", targetId: "bands", type: "edge"},
      {id: "b", sourceId: "bands", targetId: "out", type: "edge"}
    ]}'
}
decisions='[]'
for rules in "${SIZES[@]}"; do
  key="limits-$rules"
  table "$rules" > "$work/graph.json"
  bytes=$(stat -c %s "$work/graph.json")
  last=$((rules - 1)).5
  expected="b$((rules - 1))"
  entry_json=$(jq -n --argjson r "$rules" --argjson b "$bytes" '{rules: $r, graphBytes: $b}')
  # Studio's simulator, in process.
  jq -n --slurpfile g "$work/graph.json" --argjson s "$last" \
    '{decisions: {table: $g[0]}, key: "table", context: {score: $s}}' > "$work/simulate.json"
  simulated=$(curl -sS -o "$work/simulated.json" -w '%{http_code} %{time_total}' -b "$JAR" \
    -H 'x-donka-csrf: 1' -H 'content-type: application/json' -X POST "$API/simulate" \
    --data-binary "@$work/simulate.json")
  if [ "${simulated%% *}" != 200 ] || [ "$(jq -r '.result.band // empty' "$work/simulated.json")" != "$expected" ]; then
    entry_json=$(jq --arg s "$simulated" --arg body "$(head -c 300 "$work/simulated.json")" \
      '. + {refused: "Studio simulator answered \($s): \($body)"}' <<<"$entry_json")
    decisions=$(jq --argjson e "$entry_json" '. + [$e]' <<<"$decisions")
    echo "measure-limits: $rules rules refused by the simulator ($simulated)"
    break
  fi
  entry_json=$(jq --argjson t "${simulated#* }" '. + {studioSimulateSeconds: $t}' <<<"$entry_json")
  # Saved, released and deployed to staging, then served by the Runtime.
  project=$(studio GET "/projects/by-key/$key" 2>/dev/null | jq -r '.id // empty' || true)
  if [ -z "$project" ]; then
    project=$(studio POST /projects "$(jq -n --arg k "$key" '{key: $k, name: $k}')" | jq -r .id)
  fi
  jq -n --slurpfile g "$work/graph.json" '{key: "bands", content: $g[0]}' > "$work/decision.json"
  if ! decision=$(studio_file POST "/projects/$project/decisions" "$work/decision.json" 2>&1); then
    entry_json=$(jq --arg body "$(head -c 300 <<<"$decision")" '. + {refused: "Studio did not save it: \($body)"}' <<<"$entry_json")
    decisions=$(jq --argjson e "$entry_json" '. + [$e]' <<<"$decisions")
    echo "measure-limits: $rules rules not saved"
    break
  fi
  studio POST "/projects/$project/decisions/$(jq -r .id <<<"$decision")/versions" \
    "$(jq -n --argjson r "$(jq .revision <<<"$decision")" '{message: "Limits", revision: $r}')" >/dev/null
  release=$(studio POST "/projects/$project/releases" '{"bump": "minor", "notes": "Limits"}' | jq -r .id)
  token=$(studio POST "/projects/$project/environments/staging/tokens" '{"name": "limits"}' | jq -r .token)
  jq -n --argjson s "$last" '[{score: $s}]' > "$work/inputs.json"
  deployed=$(date +%s.%N)
  studio POST "/projects/$project/environments/staging/deployments" \
    "$(jq -n --arg id "$release" '{releaseId: $id}')" >/dev/null
  served=
  for _ in $(seq 1 1200); do
    answer=$(curl -s -X POST "$RUNTIME_URL/api/projects/$key/evaluate/bands" \
      -H "X-Access-Token: $token" -H 'content-type: application/json' \
      --data "{\"context\": {\"score\": $last}}" || true)
    if [ "$(jq -r '.result.band // empty' <<<"$answer" 2>/dev/null)" = "$expected" ]; then
      served=$(echo "$(date +%s.%N) - $deployed" | bc | xargs printf '%.2f')
      break
    fi
    sleep 0.1
  done
  if [ -z "$served" ]; then
    entry_json=$(jq --arg a "$(head -c 300 <<<"${answer:-}")" '. + {refused: "the Runtime did not serve it within two minutes: \($a)"}' <<<"$entry_json")
    decisions=$(jq --argjson e "$entry_json" '. + [$e]' <<<"$decisions")
    echo "measure-limits: $rules rules not served by the Runtime"
    break
  fi
  load "$key" bands "$token" inputs.json 20 10 > "$work/run.json"
  entry_json=$(jq --argjson s "$served" --slurpfile run "$work/run.json" --argjson m "$(mib runtime)" \
    '. + {servedSeconds: $s, runtime: {rate: 20, p50_ms: $run[0].p50_ms, p95_ms: $run[0].p95_ms, p99_ms: $run[0].p99_ms, errors: $run[0].errors}, runtimeMemoryMiB: $m}' \
    <<<"$entry_json")
  decisions=$(jq --argjson e "$entry_json" '. + [$e]' <<<"$decisions")
  echo "measure-limits: $(jq -c . <<<"$entry_json")"
done
results=$(jq --argjson d "$decisions" '.largestDecision = $d' <<<"$results")

echo "$results" > "$out"
echo "measure-limits: written to $out"
