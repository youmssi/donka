#!/usr/bin/env bash
# Donka on one machine (DNK-108), as `./donka-local up --mode demo --yes` starts it: Studio, the
# staging Runtime and Fieldkit, connected by the tokens Studio writes at its first start.
#
#   scripts/check-local.sh
#
# The images must exist as donka.local/donka-studio:dev and donka.local/donka-runtime:dev, and
# donka.local/fieldkit:dev to check Fieldkit itself (`--images local`). Without Fieldkit's image,
# the check sends what Fieldkit would send, with Fieldkit's tokens. With it, the request must also
# reach Studio's follow-up queue, and a form owner must sign up on Fieldkit's own database. It
# leaves nothing running.
# Needs Docker with Compose, curl and jq.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
local_cli="$root/workspace/donka-local"
STUDIO_URL=http://localhost:8080
RUNTIME_URL=http://localhost:8090
FIELDKIT_URL=http://localhost:8070
API="$STUDIO_URL/api/v1"
PASSWORD="local check passphrase"
JAR="$(mktemp)"
install="$(cd "$root/.." && pwd)/.donka-local/install"
dc() { (cd "$install" && docker compose -p donka-local "$@"); }

fail() {
  echo "check-local: $*" >&2
  dc logs --tail 60 app runtime fieldkit >&2 || true
  exit 1
}
cleanup() {
  DONKA_LANG=en "$local_cli" reset >/dev/null 2>&1 || true
  rm -f "$JAR"
}
trap cleanup EXIT
studio() {
  curl -sS --fail-with-body -b "$JAR" -c "$JAR" -H 'x-donka-csrf: 1' \
    -H 'content-type: application/json' -X "$1" "$API$2" ${3:+--data "$3"}
}
wait_for() {
  for _ in $(seq 1 120); do curl -sf "$1" >/dev/null && return 0; sleep 1; done
  fail "no answer on $1"
}
# A token Studio wrote in the wiring volume, read as Studio's user (the files are 0600).
token() {
  docker run --rm -u 65532 -v donka-local_wiring:/wiring:ro postgres:18-alpine \
    cat "/wiring/fieldkit/$1" 2>/dev/null || true
}

DONKA_LANG=en "$local_cli" up --mode demo --images local --yes
wait_for "$API/health"
wait_for "$RUNTIME_URL/api/health"

# Studio wrote Fieldkit's two tokens at its first start.
runtime_token=
for _ in $(seq 1 60); do
  runtime_token="$(token fieldkit-runtime-token)"
  [ -n "$runtime_token" ] && break
  sleep 1
done
studio_token="$(token fieldkit-studio-token)"
[ -n "$runtime_token" ] && [ -n "$studio_token" ] || fail "Studio did not write Fieldkit's tokens"

# The Runtime accepts Fieldkit's token once the release carrying it is published, and the
# credit-application decision declares the form's contract.
# Studio names each decision by its key in the artifact, so the path is /evaluate/<key>.
contract=
rules=
for _ in $(seq 1 60); do
  rules=$(curl -s -w '\n%{http_code}' -H "X-Access-Token: $runtime_token" "$RUNTIME_URL/api/rules/retail-credit")
  contract=$(sed '$d' <<<"$rules" \
    | jq -c '.paths["/evaluate/credit-application"].post["x-gorules"].hasInputSchema' 2>/dev/null || true)
  [ "$contract" = true ] && break
  sleep 1
done
if [ "$contract" != true ]; then
  paths=$(sed '$d' <<<"$rules" | jq -c '.paths | keys' 2>/dev/null || true)
  fail "the Runtime does not serve credit-application's contract to Fieldkit (HTTP $(tail -n1 <<<"$rules"), paths ${paths:-none})"
fi

answers='{"loan.amount": 2500000, "loan.termMonths": 36, "applicant.nationalId": "CM-100",
  "applicant.age": 38, "applicant.employment": "public", "applicant.monthsInJob": 96,
  "applicant.monthlyIncome": 450000, "applicant.monthlyDebtPayments": 40000,
  "applicant.salaryDomiciled": true}'
if grep -qx fieldkit <<<"$(dc ps --status running --services)"; then
  # Fieldkit restarts until the tokens exist; then its form comes from the release.
  wait_for "$FIELDKIT_URL/api/health"
  for _ in $(seq 1 60); do
    curl -sf "$FIELDKIT_URL/api/forms/pret-personnel/contract" >/dev/null && break
    sleep 1
  done
  reply=$(curl -sS --fail-with-body -H 'content-type: application/json' \
    -X POST "$FIELDKIT_URL/api/forms/pret-personnel/submissions" \
    --data "{\"answers\": $answers, \"consent\": true, \"locale\": \"fr\"}") \
    || fail "Fieldkit refused the form: $reply"
  reference=$(jq -r .reference <<<"$reply")
  [ "$(jq -r .outcome <<<"$reply")" = favourable ] || fail "unexpected result: $reply"
  fieldkit_ran=1
else
  echo "check-local: no Fieldkit image; sending what Fieldkit sends, with its tokens"
  reference="LOCAL-$(date +%s)"
  request=$(jq -n --argjson a "$answers" \
    '{context: {applicant: {nationalId: $a["applicant.nationalId"], age: $a["applicant.age"],
      employment: $a["applicant.employment"], monthsInJob: $a["applicant.monthsInJob"],
      monthlyIncome: $a["applicant.monthlyIncome"],
      monthlyDebtPayments: $a["applicant.monthlyDebtPayments"],
      salaryDomiciled: $a["applicant.salaryDomiciled"]},
      loan: {amount: $a["loan.amount"], termMonths: $a["loan.termMonths"]}}}')
  decided=$(curl -sS --fail-with-body -H 'content-type: application/json' \
    -H "X-Access-Token: $runtime_token" -H "X-Donka-Reference: $reference" \
    -X POST "$RUNTIME_URL/api/projects/retail-credit/evaluate/credit-application" --data "$request") \
    || fail "the Runtime refused Fieldkit's token: $decided"
  [ "$(jq -r .result.decision <<<"$decided")" = approve ] || fail "unexpected decision: $decided"
  # The intake route knows Fieldkit's token: an empty request is invalid, not unauthorised.
  status=$(curl -s -o /dev/null -w '%{http_code}' -H 'content-type: application/json' \
    -H "Authorization: Bearer $studio_token" -X POST "$API/intake/requests" --data '{}')
  case "$status" in 400|422) ;; *) fail "the intake route answered $status to Fieldkit's token" ;; esac
fi

# The decision is recorded in Studio under its reference.
link=$(dc logs app | grep -o 'setup-password/?token=[A-Za-z0-9_-]*' | head -1)
[ -n "$link" ] || fail "no password-setup link in Studio's logs"
studio POST /auth/password-setup "{\"token\": \"${link#*token=}\", \"password\": \"$PASSWORD\"}" >/dev/null
studio POST /auth/sign-in "{\"email\": \"admin@donka.local\", \"password\": \"$PASSWORD\"}" >/dev/null
project=$(studio GET /projects/by-key/retail-credit | jq -r .id)
recorded=0
for _ in $(seq 1 60); do
  recorded=$(studio GET "/projects/$project/decision-log?reference=$reference" | jq -r .total)
  [ "$recorded" -ge 1 ] 2>/dev/null && break
  sleep 1
done
[ "${recorded:-0}" -ge 1 ] || fail "the decision $reference is not in Studio's decision log"
if [ -n "${fieldkit_ran:-}" ]; then
  # Fieldkit sent the request on to Studio: it waits in the follow-up queue under its reference.
  queued=0
  for _ in $(seq 1 60); do
    queued=$(studio GET "/projects/$project/requests" \
      | jq --arg r "$reference" '[.items[] | select(.reference == $r)] | length')
    [ "$queued" -ge 1 ] 2>/dev/null && break
    sleep 1
  done
  [ "${queued:-0}" -ge 1 ] || fail "Fieldkit's request $reference is not in Studio's follow-up queue"
  # Fieldkit has its own database: it is ready with it, and a form owner signs up at /account.
  curl -sf "$FIELDKIT_URL/ready" >/dev/null || fail "Fieldkit is not ready with its database"
  owner=$(curl -sS --fail-with-body -H 'content-type: application/json' -H "Origin: $FIELDKIT_URL" \
    -X POST "$FIELDKIT_URL/api/auth/sign-up/email" \
    --data "{\"email\": \"owner@donka.local\", \"password\": \"$PASSWORD\", \"name\": \"Owner\"}") \
    || fail "a form owner could not sign up in Fieldkit: $owner"
  [ "$(jq -r .user.email <<<"$owner")" = owner@donka.local ] || fail "unexpected sign-up answer: $owner"
fi
echo "check-local: the demo's journey works (reference $reference)"
