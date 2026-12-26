#!/usr/bin/env bash
# Measured performance (DNK-67), on an installation made from the published images and left
# running by `DONKA_INSTALL_DIR=<dir> scripts/check-install.sh <studio> <runtime> demo`:
#
#   scripts/check-performance.sh <installation folder> [full]
#
# 0. Studio search (including the exact count) and replay over a synthetic 60-month sample.
# 1. Each starter pack's entry decision, and retail-credit's credit-application, which calls the
#    demo's fake bureau (a mocked connector), through the staging Runtime: p50/p95/p99 at the
#    target rate, then the maximum throughput. The inputs are the packs' own test scenarios.
# 2. The decision-log feed keeps up: every decision answered at the target rate is in Studio's
#    log within the target delay.
# 3. Studio stops while the Runtime answers: decisions keep their latency and, within the
#    Runtime's queue, none is lost; beyond it, records are dropped (counted in the Runtime's log)
#    and decisions still keep their latency.
#
# The results go to performance.json (or $DONKA_PERFORMANCE_OUT) and are checked against the
# published targets (docs/performance.json) and against references: a Runtime maximum throughput
# more than 30% below the latest released Runtime, measured right after it on the same machine,
# or Studio pooled p95 more than 20% (at least 10 ms) above the baseline for the same hardware,
# fails. When the released Runtime cannot be measured, the Runtime is compared with the baseline
# for the same hardware instead. Unknown hardware must meet absolute targets and reports that the
# relative comparison was skipped. Runtime latency at the
# target rate is held to the targets only: on a shared runner it moves between runs (2 to 20 ms
# at p99) far more than a regression would. `full` runs longer, for the published figures; CI
# runs the short version. The Studio image's donka-admin generates the load.
set -euo pipefail

dir="${1:?usage: scripts/check-performance.sh <installation folder> [full]}"
full="${2:-}"
root="$(cd "$(dirname "$0")/.." && pwd)"
targets="$root/docs/performance.json"
out="${DONKA_PERFORMANCE_OUT:-$root/performance.json}"
STUDIO_URL=http://localhost:8080
RUNTIME_URL=http://localhost:8090
API="$STUDIO_URL/api/v1"
PASSWORD="installation check passphrase"
JAR="$(mktemp)"
work="$(mktemp -d)"
# The inputs, read by donka-admin in the Studio image, which runs as its own user.
chmod 755 "$work"
rate=$(jq -r .targets.runtime.rate "$targets")
if [ -n "$full" ]; then seconds=60; max_seconds=30; else seconds=15; max_seconds=10; fi

fail() {
  echo "check-performance: $*" >&2
  if [ "${GITHUB_ACTIONS:-}" = true ]; then
    # The complete metrics stay in the log/artifact; keep the check annotation concise.
    local reason="$*"
    reason="${reason%%:*}"
    reason="${reason//%/%25}"
    reason="${reason//$'\r'/%0D}"
    reason="${reason//$'\n'/%0A}"
    echo "::error title=Performance check::$reason"
  fi
  exit 1
}
cleanup() { rm -rf "$JAR" "$work"; }
trap cleanup EXIT
studio() {
  curl -sS --fail-with-body -b "$JAR" -c "$JAR" -H 'x-donka-csrf: 1' \
    -H 'content-type: application/json' -X "$1" "$API$2" ${3:+--data "$3"}
}
cd "$dir"
image="$(grep '^DONKA_REGISTRY=' .env | cut -d= -f2- || true)"
image="${image:-ghcr.io/youmssi}/donka-studio:$(grep '^DONKA_VERSION=' .env | cut -d= -f2-)"
# load <project> <decision> <inputs file> <--rate N | --concurrency N> <seconds> [warm-up]
load() {
  docker run --rm --network host -v "$work:/work:ro" -e DONKA_RUNTIME_TOKEN="${tokens[$1]}" \
    "$image" donka-admin load-test --url "$RUNTIME_URL/api/projects/$1/evaluate/$2" \
    --inputs "/work/$3" "$4" "$5" --seconds "$6" --warmup "${7:-3}"
}
# ready <project> <decision>: the release reaches the Runtime within a few seconds of its
# deployment.
served() {
  for _ in $(seq 1 60); do
    curl -sf -X POST "$RUNTIME_URL/api/projects/$1/evaluate/$2" \
      -H "X-Access-Token: ${tokens[$1]}" -H 'content-type: application/json' \
      --data "$(jq -c '{context: .[0]}' "$work/$1-$2.json")" >/dev/null && return 0
    sleep 1
  done
  return 1
}
ready() { served "$1" "$2" || fail "$1/$2 is not served by the Runtime"; }
# maximum <project> <decision>: the median of three windows at maximum throughput.
maximum() {
  local samples=()
  for _ in 1 2 3; do
    samples+=("$(load "$1" "$2" "$1-$2.json" --concurrency 32 "$max_seconds")")
  done
  printf '%s\n' "${samples[@]}" | node "$root/scripts/performance-throughput.mjs"
}
# The newest released Runtime image (x.y.z), or DONKA_PERFORMANCE_REFERENCE.
reference_image() {
  if [ -n "${DONKA_PERFORMANCE_REFERENCE:-}" ]; then echo "$DONKA_PERFORMANCE_REFERENCE"; return 0; fi
  local repo=youmssi/donka-runtime token tag
  token=$(curl -sSf "https://ghcr.io/token?scope=repository:$repo:pull" | jq -r .token) || return 1
  tag=$(curl -sSf -H "Authorization: Bearer $token" "https://ghcr.io/v2/$repo/tags/list" \
    | jq -r '.tags[] | select(test("^[0-9]+\\.[0-9]+\\.[0-9]+$"))' | sort -V | tail -1) || return 1
  [ -n "$tag" ] || return 1
  echo "ghcr.io/$repo:$tag"
}
logged() { studio GET "/projects/${ids[$1]}/decision-log?limit=1" | jq .total; }
# wait_logged <project> <count>: seconds until the log holds <count> records, or fails after 60.
wait_logged() {
  local started
  started=$(date +%s.%N)
  for _ in $(seq 1 240); do
    if [ "$(logged "$1")" -ge "$2" ]; then
      echo "$(date +%s.%N) - $started" | bc | xargs printf '%.1f\n'
      return 0
    fi
    sleep 0.25
  done
  echo -1
}

studio POST /auth/sign-in "{\"email\": \"admin@donka.local\", \"password\": \"$PASSWORD\"}" >/dev/null

# Every pack live on staging, with a Runtime token; retail-credit is the demo's.
declare -A ids tokens
for pack in $(studio GET /packs | jq -r '.items[].key'); do
  id=$(studio GET "/projects/by-key/$pack" 2>/dev/null | jq -r '.id // empty' || true)
  if [ -z "$id" ]; then
    id=$(studio POST "/packs/$pack/import" "$(jq -n --arg k "$pack" '{key: $k, name: $k}')" | jq -r .project.id)
    release=$(studio POST "/projects/$id/releases" '{"bump": "minor", "notes": "Performance"}' | jq -r .id)
    studio POST "/projects/$id/environments/staging/deployments" "$(jq -n --arg id "$release" '{releaseId: $id}')" >/dev/null
  fi
  ids[$pack]=$id
  tokens[$pack]=$(studio POST "/projects/$id/environments/staging/tokens" '{"name": "performance"}' | jq -r .token)
done

# What to measure: each pack's entry decision, and the decision that calls the bureau.
measured=()
for pack in "${!ids[@]}"; do
  entry=$(jq -r .entry "$root/packs/$pack/pack.json")
  measured+=("$pack/$entry")
  for decision in $(jq -r '.decisions[]' "$root/packs/$pack/pack.json"); do
    grep -q '"donka.connector"' "$root/packs/$pack/decisions/$decision.json" \
      && [ "$decision" != "$entry" ] && measured+=("$pack/$decision")
  done
done
IFS=$'\n' measured=($(sort <<<"${measured[*]}")); unset IFS

# Studio is measured before Runtime load and outages, with no feed backlog. Its synthetic
# records go through the authenticated feed: encryption and monthly partitioning are unchanged.
studio_pack=kyc-risk-rating
studio_decision=$(jq -r .entry "$root/packs/$studio_pack/pack.json")
jq --arg d "$studio_decision" '[.[] | select(.decision == $d) | .input]' \
  "$root/packs/$studio_pack/scenarios.json" > "$work/$studio_pack-$studio_decision.json"
ready "$studio_pack" "$studio_decision"
curl -sS --fail-with-body -X POST "$RUNTIME_URL/api/projects/$studio_pack/evaluate/$studio_decision" \
  -H "X-Access-Token: ${tokens[$studio_pack]}" -H 'content-type: application/json' \
  --data "$(jq -c '{context: .[0]}' "$work/$studio_pack-$studio_decision.json")" > "$work/answer.json"
jq -e --slurpfile answer "$work/answer.json" '{input: .[0], output: $answer[0].result} | select(.output != null)' \
  "$work/$studio_pack-$studio_decision.json" > "$work/studio-fixture.json"
# A separate project keeps the measured corpus stable: calibration requests to the Runtime
# may reach its own log asynchronously, but never this project's log.
studio_key=$(node --input-type=module -e \
  'const {projectKey} = await import(process.argv[1]); process.stdout.write(projectKey())' \
  "file://$root/scripts/studio-performance.mjs")
studio_project=$(studio POST "/packs/$studio_pack/import" "$(jq -n --arg k "$studio_key" '{key: $k, name: "Studio performance"}')" | jq -er .project.id)
studio_release=$(studio POST "/projects/$studio_project/releases" '{"bump": "minor", "notes": "Studio performance"}' | jq -er .id)
deployment=$(studio POST "/projects/$studio_project/environments/staging/deployments" "$(jq -n --arg id "$studio_release" '{releaseId: $id}')" | jq -er .id)
for _ in $(seq 1 60); do
  publication=$(studio GET "/projects/$studio_project/environments/staging/deployments" | jq -r --arg id "$deployment" '.items[] | select(.id == $id) | .status')
  [ "$publication" = published ] && break
  [ "$publication" != failed ] || fail "Studio performance release failed to publish"
  sleep 1
done
[ "$publication" = published ] || fail "Studio performance release did not publish"
DONKA_PERFORMANCE_STUDIO_URL="$STUDIO_URL" DONKA_PERFORMANCE_EMAIL=admin@donka.local \
DONKA_PERFORMANCE_PASSWORD="$PASSWORD" DONKA_PERFORMANCE_PROJECT="$studio_project" \
DONKA_PERFORMANCE_RELEASE="$studio_release" \
DONKA_PERFORMANCE_DECISION="$studio_decision" DONKA_PERFORMANCE_FIXTURE="$work/studio-fixture.json" \
DONKA_PERFORMANCE_STUDIO_OUT="$out" node "$root/scripts/studio-performance.mjs" --disposable ${full:+full}
results=$(cat "$out")
# The feed keeps up: every decision answered is in the log within the target delay.
feed_pack=kyc-risk-rating
feed_decision=$(jq -r .entry "$root/packs/$feed_pack/pack.json")
jq --arg d "$feed_decision" '[.[] | select(.decision == $d) | .input]' \
  "$root/packs/$feed_pack/scenarios.json" > "$work/$feed_pack-$feed_decision.json"
ready "$feed_pack" "$feed_decision"
before=$(logged "$feed_pack")
run=$(load "$feed_pack" "$feed_decision" "$feed_pack-$feed_decision.json" --rate "$rate" "$seconds" 0)
lag=$(wait_logged "$feed_pack" $((before + $(jq .answered <<<"$run"))))
echo "check-performance: the feed recorded $(jq .answered <<<"$run") decisions, the last ${lag}s after the load"
results=$(jq --argjson s "$(jq .answered <<<"$run")" --argjson l "$lag" '.feed = {sent: $s, lagSeconds: $l}' <<<"$results")

# outage <seconds of load> <seconds Studio is stopped>: the Runtime's answers while Studio is
# away, and the records that reach the log once it is back.
outage() {
  local before run lost
  before=$(logged "$feed_pack")
  load "$feed_pack" "$feed_decision" "$feed_pack-$feed_decision.json" --rate "$rate" "$1" 0 > "$work/outage.json" &
  local loader=$!
  sleep 3
  docker compose stop app >/dev/null 2>&1
  sleep "$2"
  docker compose start app >/dev/null 2>&1
  wait "$loader"
  run=$(cat "$work/outage.json")
  for _ in $(seq 1 120); do curl -sf "$API/ready" >/dev/null && break; sleep 1; done
  studio POST /auth/sign-in "{\"email\": \"admin@donka.local\", \"password\": \"$PASSWORD\"}" >/dev/null
  # The Runtime retries with backoff (up to 30 s): give it time to deliver what it holds.
  wait_logged "$feed_pack" $((before + $(jq .answered <<<"$run"))) >/dev/null || true
  sleep 5
  lost=$(( before + $(jq .answered <<<"$run") - $(logged "$feed_pack") ))
  jq --argjson lost "$lost" '. + {lost: $lost}' <<<"$run"
}
short=$(outage 30 15)
echo "check-performance: Studio stopped 15 s within the Runtime's queue: $short"
# A queue of 500 records: a 15 s outage at the target rate overflows it.
printf 'services:\n  runtime:\n    environment:\n      DECISION_LOG__QUEUE_CAPACITY: "500"\n' \
  > docker-compose.performance.yml
COMPOSE_FILE=docker-compose.yml:docker-compose.performance.yml docker compose up -d runtime >/dev/null 2>&1
sleep 5
overflow=$(outage 30 15)
# The Runtime logs (as JSON) the running count at 1, 2, 4, 8…: the last is a lower bound.
dropped=$(docker compose logs --no-log-prefix runtime 2>&1 | grep -o '"dropped":[0-9]*' | cut -d: -f2 | sort -n | tail -1)
echo "check-performance: Studio stopped 15 s beyond the queue: $overflow; the Runtime logged ${dropped:-0} dropped"
rm docker-compose.performance.yml
docker compose up -d runtime >/dev/null 2>&1
results=$(jq --argjson s "$short" --argjson o "$overflow" --argjson d "${dropped:-0}" \
  '.outage = {withinQueue: $s, beyondQueue: ($o + {droppedLogged: $d})}' <<<"$results")

# Then each decision, at the target rate and as fast as the Runtime answers. The fastest runs
# overflow the Runtime's decision-log queue by design (thousands a second for seconds): they come
# last, after the feed is measured on a Runtime that holds no backlog.
for target in "${measured[@]}"; do
  pack="${target%/*}"; decision="${target#*/}"
  jq --arg d "$decision" '[.[] | select(.decision == $d) | .input]' \
    "$root/packs/$pack/scenarios.json" > "$work/$pack-$decision.json"
  [ "$(jq length "$work/$pack-$decision.json")" -gt 0 ] || fail "$target has no scenario to send"
  ready "$pack" "$decision"
  at_rate=$(load "$pack" "$decision" "$pack-$decision.json" --rate "$rate" "$seconds")
  maximum=$(maximum "$pack" "$decision")
  connector=$(grep -q '"donka.connector"' "$root/packs/$pack/decisions/$decision.json" && echo true || echo false)
  echo "check-performance: $target at $rate/s: $at_rate; maximum median: $maximum"
  results=$(jq --arg t "$target" --argjson r "$at_rate" --argjson m "$maximum" --argjson c "$connector" \
    '.runtime[$t] = {connector: $c, atRate: $r, maximum: $m}' <<<"$results")
done

# Then the latest released Runtime, on the same machine a few minutes later (ADR-008): GitHub's
# runners differ by tens of percent from one run to the next, even on one processor model, while
# two Runtimes measured back to back share whatever the machine gives them. Without the release
# (no registry, an image that cannot serve these releases, or an error in a window), the
# candidate is compared with the baseline for the same hardware.
reference=$(jq -n '{image: null, runtime: null, unavailable: null}')
if ! image_ref=$(reference_image); then
  reference=$(jq '.unavailable = "the registry did not list a released Runtime"' <<<"$reference")
elif ! docker pull -q "$image_ref" >/dev/null 2>&1; then
  reference=$(jq --arg i "$image_ref" '.image = $i | .unavailable = "the image could not be pulled"' <<<"$reference")
else
  printf 'services:\n  runtime:\n    image: %s\n' "$image_ref" > docker-compose.reference.yml
  COMPOSE_FILE=docker-compose.yml:docker-compose.reference.yml docker compose up -d runtime >/dev/null 2>&1
  measured_reference='{}'
  for target in "${measured[@]}"; do
    pack="${target%/*}"; decision="${target#*/}"
    if ! served "$pack" "$decision"; then
      measured_reference="\"it does not serve $target\""; break
    fi
    reference_maximum=$(maximum "$pack" "$decision")
    if ! jq -e '.errors == 0 and .sent == .answered' <<<"$reference_maximum" >/dev/null; then
      measured_reference="\"it failed requests on $target\""; break
    fi
    echo "check-performance: released Runtime, $target maximum median: $reference_maximum"
    measured_reference=$(jq --arg t "$target" --argjson m "$reference_maximum" '.[$t] = {maximum: $m}' <<<"$measured_reference")
  done
  rm docker-compose.reference.yml
  docker compose up -d runtime >/dev/null 2>&1
  reference=$(jq --arg i "$image_ref" --argjson r "$measured_reference" \
    '.image = $i | if ($r | type) == "string" then .unavailable = $r else .runtime = $r end' <<<"$reference")
fi
results=$(jq --argjson r "$reference" '.reference = $r' <<<"$results")

# A window that the machine slows for the candidate alone would fail a good build: a decision more
# than the margin below the release is measured again on the candidate, after the release, and
# keeps the faster median (an error in either window is kept). A slower Runtime is slower in both.
if jq -e '.runtime != null' <<<"$reference" >/dev/null; then
  margin=$(jq -r '.baseline.runtime.margin // .margin' "$targets")
  for target in "${measured[@]}"; do
    jq -e --arg t "$target" --argjson m "$margin" \
      '.runtime[$t].maximum.throughput < .reference.runtime[$t].maximum.throughput * (1 - $m)' \
      <<<"$results" >/dev/null || continue
    pack="${target%/*}"; decision="${target#*/}"
    ready "$pack" "$decision"
    again=$(maximum "$pack" "$decision")
    echo "check-performance: $target measured again after the released Runtime: $again"
    results=$(jq --arg t "$target" --argjson a "$again" '
      .runtime[$t] |= (.firstMaximum = .maximum.throughput
        | if .maximum.errors > 0 or .maximum.sent != .maximum.answered then .
          elif $a.errors > 0 or $a.sent != $a.answered or $a.throughput > .maximum.throughput then .maximum = $a
          else . end)' <<<"$results")
  done
fi

cpu_model=$(grep -m1 '^model name' /proc/cpuinfo | cut -d: -f2- | sed 's/^ *//')
results=$(jq --arg m "$(uname -m)" --arg c "$(nproc)" --arg model "$cpu_model" --arg full "${full:-short}" \
  '. + {machine: {cpuModel: $model, cpus: ($c | tonumber), arch: $m}, run: $full}' <<<"$results")
echo "$results" > "$out"

if [ "${GITHUB_ACTIONS:-}" = true ]; then
  # Numeric results fit in the check's 4096-character notice, even when full logs are unavailable.
  notice=$(jq -c '{machine, run, feed,
    outage: (.outage | map_values({sent, answered, errors, p95_ms, p99_ms, lost, droppedLogged})),
    runtime: (.runtime | map_values({connector,
      atRate: (.atRate | {sent, answered, errors, p95_ms, p99_ms, throughput}),
      maximum: (.maximum | {sent, answered, errors, throughput, sampleCount,
        sampleThroughputs: [.samples[].throughput]}), firstMaximum})),
    reference: {image: .reference.image, unavailable: .reference.unavailable,
      runtime: (.reference.runtime // {} | map_values(.maximum.throughput))}}' "$out")
  notice="${notice//%/%25}"
  echo "::notice title=Runtime performance::$notice"
fi

# The published targets, then no regression beyond the margin against the baseline.
jq -e --slurpfile t "$targets" '
  ($t[0].targets) as $t
  | [ .runtime[] | select(.connector | not) | .atRate | (.p95_ms <= $t.runtime.p95_ms and .p99_ms <= $t.runtime.p99_ms and .errors == 0) ] | all' \
  "$out" >/dev/null || fail "a decision without connector misses p95 or p99 at $rate/s: $(jq -c .runtime "$out")"
jq -e --slurpfile t "$targets" '($t[0].targets.feed.lag_seconds) as $max | .feed.lagSeconds >= 0 and .feed.lagSeconds <= $max' \
  "$out" >/dev/null || fail "the feed did not keep up: $(jq -c .feed "$out")"
jq -e '.outage.withinQueue | .lost == 0 and .errors == 0' "$out" >/dev/null \
  || fail "records were lost, or decisions failed, while Studio was away: $(jq -c .outage.withinQueue "$out")"
jq -e '.outage.beyondQueue.errors == 0' "$out" >/dev/null \
  || fail "decisions failed while the Runtime's queue was full: $(jq -c .outage.beyondQueue "$out")"
# Throughput against the released Runtime measured on this machine, with the same margin.
if jq -e '.reference.runtime != null' "$out" >/dev/null; then
  jq -e --slurpfile t "$targets" '
    ($t[0].baseline.runtime.margin // $t[0].margin) as $margin | .reference.runtime as $ref
    | [ .runtime | to_entries[] | . as $e
        | $ref[$e.key] != null
          and $e.value.maximum.sampleCount == 3
          and $e.value.maximum.errors == 0
          and $e.value.maximum.sent == $e.value.maximum.answered
          and $e.value.maximum.throughput >= $ref[$e.key].maximum.throughput * (1 - $margin) ] | all' \
    "$out" >/dev/null || fail "a maximum-throughput sample has errors or the median fell more than the margin below the released Runtime ($(jq -r .reference.image "$out")) on the same machine: $(jq -c '{runtime: (.runtime | map_values(.maximum.throughput)), released: (.reference.runtime | map_values(.maximum.throughput))}' "$out")"
  echo "check-performance: the targets hold, and no throughput fell beyond the margin below $(jq -r .reference.image "$out") ($out)"
  exit 0
fi
message="The released Runtime was not measured: $(jq -r .reference.unavailable "$out"); throughput is compared with the baseline for this hardware."
echo "check-performance: $message"
if [ "${GITHUB_ACTIONS:-}" = true ]; then
  echo "::notice title=Runtime performance reference::$message"
fi
# Throughput is compared only with the profile of the same CPU model, core count and
# architecture (ADR-008): GitHub assigns different processors, about twice as fast as each other.
profile=$(jq -c --slurpfile t "$targets" '
  def key: [(.cpuModel | ascii_downcase | gsub("\\s+"; " ") | ltrimstr(" ") | rtrimstr(" ")), .cpus, .arch];
  (.machine | key) as $k
  | [$t[0].baseline.runtime.profiles[]? | select(.machine | key == $k)]' "$out")
case $(jq length <<<"$profile") in
  1) ;;
  0)
    message="No Runtime baseline for $(jq -c .machine "$out"); absolute targets passed and throughput comparison was skipped."
    echo "check-performance: $message ($out)"
    if [ "${GITHUB_ACTIONS:-}" = true ]; then
      echo "::notice title=Runtime performance baseline::$message"
    fi
    exit 0 ;;
  *) fail "several Runtime baselines match $(jq -c .machine "$out"); remove the ambiguous profile" ;;
esac
jq -e --argjson p "$profile" --slurpfile t "$targets" '
  ($t[0].baseline.runtime.margin // $t[0].margin) as $margin | $p[0].decisions as $base
  | [ .runtime | to_entries[] | . as $e
      | $base[$e.key] != null
        and $e.value.maximum.sampleCount == 3
        and $e.value.maximum.errors == 0
        and $e.value.maximum.sent == $e.value.maximum.answered
        and $e.value.maximum.throughput >= $base[$e.key].maximum.throughput * (1 - $margin) ] | all' \
  "$out" >/dev/null || fail "a maximum-throughput sample has errors or the median fell more than the margin below its baseline, on $(jq -r .machine.cpuModel "$out"): $(jq -c .runtime "$out")"
echo "check-performance: the targets hold, and no throughput fell beyond the margin ($out)"
