#!/usr/bin/env bash
# The decision log on one PostgreSQL major, timed on this machine (DNK-104): run it for the
# installed major and the next one, on the same machine, before adopting a major or a feature.
#
#   sudo scripts/compare-postgres.sh <major> [records]     # e.g. 18 1000000, then 19 1000000
#
# Needs the PGDG server package of that major (/usr/lib/postgresql/<major>/bin) and a `postgres`
# system user. A throwaway cluster gets every migration and <records> synthetic records over 60
# monthly partitions (one in ten failed). It prints the median of 51 runs, in one session, of
# the search queries Studio makes (the exact count and the page) and the time of a retention
# purge keeping 36 months: 24 months dropped whole and half of the boundary month deleted.
set -euo pipefail
major="${1:?usage: scripts/compare-postgres.sh <major> [records]}"
rows="${2:-1000000}"
port=$((5500 + major))
repo="$(cd "$(dirname "$0")/.." && pwd)"
base="${DONKA_COMPARE_DIR:-/var/lib/postgresql}/compare-$major"
bin=/usr/lib/postgresql/$major/bin
rm -rf "$base"; mkdir -p "$base" /var/run/postgresql; chown postgres "$base" /var/run/postgresql
run() { su postgres -c "$*"; }
run "$bin/initdb -D $base/data -A trust -U postgres >/dev/null"
run "$bin/pg_ctl -D $base/data -o '-p $port -c shared_buffers=512MB -c max_wal_size=4GB' -l $base/log start >/dev/null"
P="psql -h /var/run/postgresql -p $port -U postgres -v ON_ERROR_STOP=1 -qAt"
until $P -c 'select 1' >/dev/null 2>&1; do sleep 0.2; done
$P -c 'create database donka'
for f in $(ls $repo/migrations/*.sql | sort); do $P -d donka -f "$f" >/dev/null; done
$P -d donka <<SQL >/dev/null
SET session_replication_role = replica;
SELECT donka_decision_records_partition(date_trunc('month', now()) - make_interval(months => m))
FROM generate_series(0, 60) m;
INSERT INTO decision_records (id, project_id, release_id, environment, decision_key, reference, status,
  outcome, evaluated_at, duration_us, received_at, token_id, key_id, nonce, payload)
SELECT gen_random_uuid(), '00000000-0000-0000-0000-000000000001', gen_random_uuid(), 'production',
  'kyc', 'ref-' || i, CASE WHEN i % 10 = 0 THEN 'failed' ELSE 'succeeded' END, 'approve',
  date_trunc('month', now()) - make_interval(months => i % 60) + make_interval(secs => (i / 60) % 2400000),
  120, now(), gen_random_uuid(), 'k1', '\x00', convert_to(repeat('x', 300), 'UTF8')
FROM generate_series(1, $rows) i;
VACUUM ANALYZE decision_records;
SQL
time_ms() { # median of 51 runs in one session, in ms
  { echo '\timing on'; for i in $(seq 51); do echo "$1;"; done; } | $P -d donka -o /dev/null \
    | sed -n 's/^Time: \([0-9.]*\) ms.*/\1/p' | tail -n +2 | sort -n | sed -n 25p
}
proj="'00000000-0000-0000-0000-000000000001'"
echo "PostgreSQL $($P -c 'show server_version')"
echo "newest_count $(time_ms "SELECT count(*) FROM decision_records WHERE project_id = $proj")"
echo "newest_page $(time_ms "SELECT id FROM decision_records WHERE project_id = $proj ORDER BY evaluated_at DESC, id DESC LIMIT 21")"
echo "status_count $(time_ms "SELECT count(*) FROM decision_records WHERE project_id = $proj AND status = 'failed'")"
echo "status_page $(time_ms "SELECT id FROM decision_records WHERE project_id = $proj AND status = 'failed' ORDER BY evaluated_at DESC, id DESC LIMIT 21")"
echo "reference $(time_ms "SELECT id FROM decision_records WHERE project_id = $proj AND reference = 'ref-500000'")"
# Purge: keep 36 months; 24 expired months dropped whole, half the boundary month deleted.
before=$($P -d donka -c "select (date_trunc('month', now()) - interval '35 months' - interval '15 days')::text")
start=$(date +%s%N)
$P -d donka <<SQL >/dev/null
BEGIN;
SET LOCAL donka.purge_before = '$before';
SELECT donka_drop_decision_records_partition(name) FROM decision_records_partitions WHERE ends_at <= '$before';
DELETE FROM decision_records WHERE evaluated_at < '$before';
COMMIT;
SQL
echo "purge_ms $(( ($(date +%s%N) - start) / 1000000 )) left=$($P -d donka -c 'select count(*) from decision_records')"
run "$bin/pg_ctl -D $base/data stop -m fast >/dev/null"
rm -rf "$base"
