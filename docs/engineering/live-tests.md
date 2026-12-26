# Live feature tests

Playwright Test opens the production Studio UI and checks real service results. The committed
suite covers authentication, People, project membership/settings, permission boundaries,
graph authoring/simulation, input contracts, versions/scenarios, release creation, token
issuance, production approval/rejection/rollback, token isolation/revocation, connector
failure policies, staging publication, real Runtime records/replay, explanations/redaction
and audit access/export, pack import/copy/export, onboarding, Runtime OpenAPI/Swagger and real
CLI sync/contracts. A separate service restart
exercises actual authentication throttling.
The reset journey deliberately holds JavaScript requests to prove static form controls stay
disabled until hydration, then exercises the real email and password change. This guards the
lost-input race described in [Playwright's hydration guidance](https://playwright.dev/docs/navigations#hydration).
The [coverage map](#feature-coverage) keeps remaining workflows explicit.

The release journey cold-loads each screen in a fresh tab and reopens the editor to verify
persisted fields. This avoids [WebKit's document-replacement cancellation bug](https://github.com/microsoft/playwright/issues/43120),
which can report departing-document requests as access-control page errors. Every tab remains
under the same page-error assertion; no errors are filtered. Each new tab is brought to the
foreground before loading, and the previous tab closes; background tabs pause publication
polling. Feature-group stories below extend client-side navigation coverage.

## Environment

Use an isolated synthetic-data installation with Studio, PostgreSQL 18, MinIO/S3, Runtime and
Mailpit. The feature override adds a production Runtime, a staging Runtime limited to three
requests per minute per token, a controlled bureau and a controlled explanation endpoint.
In that test installation's `.env`, set `DONKA_SIGN_IN_RATE_LIMIT=100` and
`DONKA_PASSWORD_RESET_RATE_LIMIT=100`: the locale/theme/browser matrix deliberately repeats
authentication. Production defaults are unchanged; default rate-limit behavior retains its
own PostgreSQL integration tests. The separate security suite below runs with small limits so
it can check actual throttling without exhausting the main journey suite's shared address.
The journeys deploy to production, which needs a licence (DNK-77). The override builds Studio
with the `development-licence-key` feature and mounts `.feature-licence.json`; issue it with
the committed development key, all modules, valid a year:

```bash
scripts/dev-licence.sh .feature-licence.json
```

A delivered Studio never trusts that key. Then start the disposable stack with:

```bash
docker compose -f docker-compose.yml -f scripts/feature-services.compose.yml --profile full up -d --build
```

Keep the same two `-f` arguments for subsequent Compose commands in this section. The override
contains public synthetic fixture secrets and must only be used for tests. The Runtime uses
`DONKA_SECRET_E2E_BUREAU_KEY`; graphs store only `E2E_BUREAU_KEY`. The bureau reports received
synthetic bodies and an authentication boolean, never the secret or request headers.
The existing `docker compose --profile full up -d --build` starts the basic stack on a
fresh test machine; follow the [installation guide](../install.md) to set the initial admin
password. Do not share its database with customer data or use a real outbound mail service.

After the main app's first administrator has a password, configure the disposable Runtime's
feed and start the explanation-enabled instance. It shares the database and encryption key
with the main app; the main app keeps explanations disabled. Starting it after bootstrap
avoids two processes competing to create the initial administrator.

```bash
export STUDIO_URL=http://localhost:8080
export DONKA_E2E_ADMIN_EMAIL=admin@donka.local
read -r -s DONKA_E2E_ADMIN_PASSWORD
export DONKA_E2E_ADMIN_PASSWORD
export DONKA_FEATURE_FEED_URL=http://app:8080/api/v1/decision-log/records
bash scripts/configure-feature-runtime.sh
docker compose --profile full --profile feature-explanations up -d --wait runtime app-explanations
```

Wait for `http://localhost:8083/api/v1/ready` and `http://localhost:8100/health` before running
the suite. The setup script signs out its temporary session and writes the feed credential to
ignored `.feature-runtime.env`, excluded from the Docker build context. Only the staging
Runtime receives it; production and limited Runtime instances keep their separate setup.

The runner requires these Node-only environment variables (also in `.env.example`):

| Variable | Test target |
|---|---|
| `DONKA_E2E_BASE_URL` | Studio origin, e.g. `http://localhost:8080` |
| `DONKA_E2E_RUNTIME_URL` | Runtime origin, e.g. `http://localhost:8090` |
| `DONKA_E2E_PRODUCTION_RUNTIME_URL` | Runtime serving `production/`, e.g. `http://localhost:8091` |
| `DONKA_E2E_LIMITED_RUNTIME_URL` | Staging Runtime with requests=3/window=60000 ms, e.g. `http://localhost:8092` |
| `DONKA_E2E_BUREAU_URL` | Controlled service reachable by Playwright, e.g. `http://localhost:8099` |
| `DONKA_E2E_CONNECTOR_URL` | Same service reachable by Runtime, e.g. `http://feature-bureau:8099` on Compose |
| `DONKA_E2E_EXPLAIN_STUDIO_URL` | Explanation-enabled Studio sharing the isolated database, e.g. `http://localhost:8083` |
| `DONKA_E2E_EXPLAIN_SERVICE_URL` | Controlled explanation endpoint reachable by Playwright, e.g. `http://localhost:8100` |
| `DONKA_E2E_MAILPIT_URL` | Local email API, e.g. `http://localhost:8025` |
| `DONKA_E2E_ADMIN_EMAIL` | Administrator of that isolated installation |
| `DONKA_E2E_ADMIN_PASSWORD` | Its test password, supplied privately |
| `DONKA_E2E_CLI_DIR` | Absolute path to the verified CLI checkout with its built `dist/main.js` |

Origins must be HTTP(S), with no path or embedded credentials. Do not commit an environment
file or print these values. In Bash, `read -r -s DONKA_E2E_ADMIN_PASSWORD` followed by `export
DONKA_E2E_ADMIN_PASSWORD` avoids putting the password in command history. Use `$env:NAME` for
process variables in PowerShell. Optional `DONKA_TEST_BROWSER_CHANNEL=msedge` selects an
installed Edge for Chromium projects; Firefox/WebKit still use their own engines.

## Run

From the repository root with Node 22 and the repository's pnpm version:

```bash
git clone https://github.com/youmssi/donka-cli.git .feature-cli
git -C .feature-cli checkout --detach 32ddc1105f5a6e7755975f0055da875c523d2b9f
pnpm --dir .feature-cli install --frozen-lockfile
pnpm --dir .feature-cli lint
pnpm --dir .feature-cli format
pnpm --dir .feature-cli typecheck
pnpm --dir .feature-cli test
export DONKA_E2E_CLI_DIR="$(pwd)/.feature-cli"
pnpm --dir apps/web install --frozen-lockfile
pnpm --dir apps/web exec playwright install --with-deps chromium
pnpm --dir apps/web test:e2e
```

The default command selects Chromium: twenty-seven tests across EN/FR, light/dark and desktop/390 px
(216 cases). To run one project while investigating a failure:

```bash
pnpm --dir apps/web exec playwright test --project=chromium-en-light-1440
```

Before a release, install all engines and run the same suite in all three (648 cases):

```bash
pnpm --dir apps/web exec playwright install --with-deps chromium firefox webkit
pnpm --dir apps/web test:e2e:release
```

### Authentication rate limits

After the main suite finishes, restart **only the disposable test installation's Studio**
with `DONKA_SIGN_IN_RATE_LIMIT=2` and `DONKA_PASSWORD_RESET_RATE_LIMIT=1`. With Compose, edit
those values in that installation's `.env`, run `docker compose --profile full up -d --wait app`
and wait for `/api/v1/ready`. Restarting clears the process-local address budgets. Do not run
other sign-in/reset clients concurrently against this process.

Set the Node runner's `DONKA_E2E_SIGN_IN_RATE_LIMIT=2` and
`DONKA_E2E_PASSWORD_RESET_RATE_LIMIT=1` to match, retain the environment variables above,
then run:

```bash
pnpm --dir apps/web test:e2e:security          # eight Chromium cases
pnpm --dir apps/web test:e2e:security:release  # 24 cases across all engines
```

Setup first proves a fresh process allows exactly the configured burst and rejects its next
request on each endpoint. This suite does not sign in an administrator or use its saved state.
Each case opens the real sign-in/reset form, consumes the configured budget through real HTTP
calls, then checks the
browser submission returns `429`, matching `Retry-After`/`retryAfterSeconds`, no session cookie,
translated retry guidance and preserved input. No response is mocked. The deliberately small
budgets give a 30/60-second refill interval; no test waits for a wall-clock window to expire.
Restore the main suite's 100/100 values and restart Studio before running its journeys again.
CI runs the main suite first and this separate restart/suite last. Security reports use their
own ignored `playwright-report-security/` directory.

CI reuses the full-stack install job after its smoke tests. The journeys are split across four
runners (`--shard`), each with its own installation built from cached layers; the smoke tests, the
CLI templates and the rate-limit suite run on the first runner only. Ordinary PRs run Chromium; PRs
targeting `main` and pushes to `main` install and run Chromium, Firefox and WebKit. Every case
uses its own browser context and unique project/recipient data. Tests are serial, with no
retries; waiting assertions observe real readiness, mail delivery and artifact reloads.

Global setup checks Studio and Mailpit, then signs in the test admin once. The release journey
checks Runtime readiness before changing project data. A private temporary auth-state file
outside report directories reaches workers; teardown
signs that session out and removes the file. Individual auth tests sign out their users, and
the release test revokes its Runtime token in cleanup. Separate service request contexts keep
Studio session cookies away from Runtime and Mailpit.

`playwright-report/` and `test-results/` are ignored by Git, formatting, lint and Docker build
context. Failure traces/screenshots are retained; CI keeps failure artifacts for three days.
They can contain synthetic test data and disposable test authentication: keep local artifacts
private and never attach raw traces or auth state to a public PR. PR screenshots must exclude
full tokens and passwords. Persistent admin auth state is never included in these artifacts.

## Guide screens

The how-to guides in the documentation (DNK-115) show pictures that these journeys take. A
journey calls `guideShot(page, testInfo, '<guide>', <step>)` from `e2e/guides.ts` at the moment a
guide's step shows; the call saves a picture only when `DONKA_GUIDE_SHOTS` names a folder, and
only in the `chromium-en-light-1440` and `chromium-fr-light-1440` projects. Each guide's number of
steps is listed in `e2e/guides.json`.

CI sets `DONKA_GUIDE_SHOTS` on each of the four runners; the `guide-screens` job puts their
pictures together and runs `node scripts/check-guide-screens.mjs <folder> <commit>`, which
fails when a listed step has no picture in either language or a picture has no step, and keeps
the folder as the `guide-screens` artifact. At a release, `images.yml` waits for CI on the
release commit and attaches its screens to the draft release as `guide-screens.tar.gz`, where the
documentation site takes them. No picture is edited by hand: a changed screen changes its picture
at the next release.

To add a step, call `guideShot` in the journey and raise the guide's count in `guides.json`; a
token or other secret on the screen is masked with the call's `mask` option.

## Feature coverage

A passing initial suite does not certify every feature. UI actions under test use the browser;
API calls create clearly identified fixtures or independently check persisted/service results.
The release and contract journeys explicitly seed `crates/engine/tests/fixtures/table.json`.
The editor journey instead creates an empty decision through the UI, drags its three nodes,
connects them, types its expression and runs the simulator. These are separate evidence.

At narrow widths the simulator keeps usable pane widths inside a labelled horizontal scroll
area. The editor journey focuses the actual Monaco input, types with the keyboard and scrolls
the output into view. It does not inject editor state or replace service responses.

| Area | Current evidence | Remaining live browser coverage |
|---|---|---|
| Identity | Invitation email, setup/mismatch, independent password reveal, keyboard reveal, required fields, sign-in/out, hydration guard, reset/single use; missing/forged/replaced links; unknown/wrong/locked account generic failure; live configured rate limits and retry guidance | Clock-dependent invitation/reset/session expiry and lockout recovery use PostgreSQL integration tests, not a timed browser wait |
| People | UI invitation with language/admin flag, pending status, resend replacing the old link, activated status without resend; non-admin UI/API denial | Account activation in the People journey is an API fixture; password acceptance has its separate UI journey |
| Projects | UI create; invite-and-add unknown person; viewer/editor/owner role changes; last-owner refusal; removal cancellation/confirmation; rename/description persisted on a fresh page; archive cancellation/confirmation/read-only/server rejection/restore | Concurrent removals/demotions use PostgreSQL integration tests; broad feature-specific permission coverage continues in DNK-52–55 |
| Permission boundaries | Viewer read-only UI; viewer/editor project/member mutations denied; viewer decision creation denied/editor allowed; other project UI unavailable/read-write 404; non-admin accounts/invitations/project creation denied; removed membership immediately loses access | Instance-admin non-membership and the full project route matrix use PostgreSQL integration tests; member fixtures sign in through the API |
| Rules and contracts | UI node creation/connections/expression, fresh-page graph persistence, real simulation and save-as-scenario; all four field types, range validation, enums, labels/PII, raw JSON validation and array/pattern schema persistence; real breaking/compatible review | Sibling resolution, simultaneous draft conflicts, viewer permissions and invalid saved schemas retain PostgreSQL integration tests; approval request/publication for the contract review are API fixtures |
| Versions/scenarios | UI save/unchanged guard, passing/failing scenario execution, field-level mismatch, draft/version and version/version diff, restore cancellation/confirmation/new version, scenario edit/JSON validation/exact mode/delete; immutable captured results after deletion | History pagination, missing sibling versions, project-wide scenario snapshots and viewer/isolation boundaries retain PostgreSQL integration tests |
| Releases/Runtime | UI release, shown-once token, staging publication, actual Runtime result and contract violations; separate owner signs in and rejects/approves production, author cannot decide, required reasons, approved rollback cancellation/confirmation restores the earlier Runtime result; live token project/environment isolation, UI revocation, independent rate budgets and health exemption | Graphs, versions, staging publication, token issuance and second-owner account activation in DNK-53 are API fixtures; concurrent decisions, stale staging requests and permission matrices retain PostgreSQL integration coverage |
| Connectors | UI settings/secret validation and fresh-page persistence; actual Studio simulation returns its mock without contacting the bureau; Runtime sends mapped nested JSON with the named secret, retries a transient 503, applies bounded timeout/failure/non-JSON/missing-secret fallback, stops when configured to fail and opens its breaker after five failures without making a sixth call | Additional failure-policy graphs are API fixtures; connector maximum caps, template errors and breaker cooldown retain connector integration tests |
| Records/explanations/audit | Real Runtime feed, reference/decision/outcome/environment/status filters, pagination, detail/trace, successful/failed replay without new connector calls, frozen-release replay after a draft change; explanation off/on/language/owner and contract redaction/provider errors; audit actions/person filters/CSV and viewer/isolation boundaries | Graphs, releases, tokens and activated member accounts are API fixtures; record date filtering, audit date filtering, retention, encryption, key rotation and append-only guarantees retain PostgreSQL integration evidence; process-level restore/reseal rehearsal remains DNK-50 |
| Packs/onboarding/CLI | UI catalogue/file import, draft/release copies, independent content/settings, export/reimport, invalid zip/key conflict; actual checklist progress and per-user tours across sign-in; owner CI-token issue/revocation and viewer denial; built CLI sync targets/checksums/nested contracts/forms against real Studio; six packaged CI template script bodies | Account activation and source-release/member/record setup are API fixtures; all catalogue packs and broader permissions retain PostgreSQL tests; separate-installation transfer remains DNK-50; hostile archive/checksum cases retain unit/controlled-service checks; hosted GitLab/Azure runner orchestration is outside the local script harness |
| Foundation/operations | [Foundation audit](foundation-evidence.md) and existing install/API e2e jobs | DNK-49 coverage/security gates; DNK-50 restore/upgrade rehearsal |

Close these gaps story by story before the Phase 1 exit gate. Add new feature journeys in the
same implementation story; keep error assertions explicit rather than hiding a failure with
a retry, timeout increase or a skipped test.

## Identity/project integration evidence

Run `cargo test -p donka-app --test auth --test invitations --test projects --locked` with
`DATABASE_URL` pointing at the isolated PostgreSQL test service. Do not overlap sqlx suites
on the same database service. These tests use the real handlers, migrations and database;
their injected clock makes expiry/recovery deterministic. They do not replace deployed
browser evidence or claim SMTP is real in the integration fixture.

| Boundary | Exact integration journeys |
|---|---|
| Link expiry | `a_setup_link_expires`, `an_invitation_link_expires`, `a_reset_link_is_short_lived` |
| Session and lockout | `five_failures_lock_the_account_for_fifteen_minutes`, `concurrent_failures_are_all_counted`, `a_reset_link_sets_a_new_password_and_ends_sessions`; the auth suite also checks idle expiry and CSRF |
| Client throttling | `sign_in_is_limited_per_client_address`, `password_reset_is_limited_per_client_address`, `forwarded_for_counts_only_through_a_trusted_proxy`; deployed UI suite separately checks configured 2/1 limits |
| Membership | `a_member_of_one_project_cannot_read_or_change_another`, `viewers_and_editors_cannot_change_the_project_or_its_members`, `administrators_are_not_implicit_members` |
| Owner concurrency | `two_owners_demoting_each_other_at_once_leave_one_owner`, `concurrent_owner_removals_and_demotions_keep_one_owner` (remove/remove and remove/demote; exactly one succeeds and one owner remains) |

DNK-51 closes this feature group's evidence gap after these checks pass. It does not close
DNK-52–55, the DNK-49 security/coverage gates or the DNK-50 operational rehearsal.

DNK-51 validation (2026-10-20): 64 main Chromium cases and eight rate-limit cases pass in all
eight UI modes, with no failures, retries or skips in the final runs. An additional eight-case
People run verifies changing the invitation's email language and independently checking the
stored value. The full Rust suite passes 258 tests, including the exact journeys above. Web
format/lint/types, 197 tests across 42 files, 950 matching catalog keys and the production export
pass. The [journey sources](../../apps/web/e2e/) and
[rate-limit sources](../../apps/web/security-probes/) are committed with the story. The full
three-engine matrix remains a release gate; these results certify Chromium for this PR.

## Editor/contract integration evidence

The browser journeys above complement the real PostgreSQL handler tests in
`apps/app/tests/{decisions,versions,scenarios,releases}.rs`:

| Boundary | Integration journeys |
|---|---|
| Shared drafts | `two_people_saving_the_same_draft_get_a_conflict_not_an_overwrite`, `two_saves_at_the_same_moment_give_one_save_and_one_conflict`; hook tests separately exercise both conflict choices |
| Simulation and permissions | `simulate_evaluates_the_draft_with_every_sibling_decision`, `viewers_open_and_simulate_but_cannot_change`, `decisions_stay_inside_their_project` |
| Version safety | `versions_cannot_be_changed_or_deleted`, `history_lists_versions_newest_first_a_page_at_a_time`, `viewers_read_the_history_but_cannot_save_or_restore`, `a_deleted_decision_keeps_its_history_and_frees_its_key` |
| Contract safety | `saving_a_version_reports_fields_the_contract_and_the_rules_disagree_on`, `a_version_with_a_broken_contract_is_refused`; release tests check frozen artifact schemas and approval comparisons |
| Scenario snapshots | `editors_write_scenarios_with_a_unique_name_per_decision`, `viewers_read_scenarios_and_other_projects_see_nothing`, `every_version_runs_the_project_scenarios_and_keeps_the_results` (including missing saved sibling versions) |

These are integration evidence, not additional deployed-browser claims. The Runtime journey
uses the real published artifact and token; it checks number bounds, integer type, enums,
booleans and array patterns, while the core release journey checks required nested fields.

DNK-52 validation (2026-10-20): 80 main Chromium cases and eight live rate-limit cases pass
across all eight UI modes. An eight-case editor follow-up verifies the same workflows with
the page returned to the top for the PR captures. The reports contain no failures, retries or
skips. Web formatting/lint/types, 197 tests across 42 files, 950 matching catalog keys, the
production export and Storybook build pass. Rust formatting, strict Clippy, all 258 tests and
Studio/Runtime engine-version agreement (2.0.1) pass. All 360 Storybook browser render checks,
including the component interactions, pass. The three-engine matrix remains a release
gate; this story's deployed browser evidence is Chromium.

## Approval/Runtime/connector integration boundaries

The deployed DNK-53 journeys use different browser sessions for the author and second owner.
The second owner signs in through the UI. Invitation/password activation, project graphs,
versions, release snapshots and staging deployments are explicitly seeded through the API.
Production requests, rejection, approval, rollback and token revocation use the UI; independent
API and Runtime calls verify their effects. Rollback changes the real evaluated output from
36 back to 24, and verifies the release id. Synthetic data and isolated tokens keep the
three-request budget independent for every UI mode.

The connector journey configures one node in the real editor, saves it, cold-loads it and
simulates it. The controlled service has zero calls until Runtime evaluation. Each failure
fixture has a unique URL, so unrelated failures cannot trip its breaker. The service's call
count, rendered nested body and authentication boolean are checked independently of the
Runtime trace. Delayed answers intentionally arrive after the node's 100 ms timeout; this
service delay is test input, not a browser synchronization sleep.

The following boundaries retain separate integration evidence:

| Boundary | Exact integration journeys |
|---|---|
| Invitation delivery | Studio `an_immediate_recipient_waits_for_the_email_transaction_to_commit` pauses SMTP after exposing the link, observes password setup waiting on the token's transaction lock, then commits delivery and verifies setup/sign-in and one-use; an unknown token is refused while delivery remains paused |
| Atomic approval | Studio `two_owners_deciding_at_once_produce_one_outcome`, `the_releases_author_cannot_approve_it`, `a_project_needs_another_owner_to_approve` |
| Publication snapshot | Studio `environment_reads_stay_consistent_during_publication` reads while the real publisher commits; live/latest/token reads use a read-only repeatable-read transaction so the UI cannot stop polling on a mixed snapshot |
| Rejection/withdrawal/rollback | Studio `rejecting_records_a_reason_and_withdrawing_is_for_the_asker`, `only_a_release_approved_for_production_can_come_back`, `a_rollback_keeps_waiting_requests_and_survives_token_changes` |
| Publication and roles | Studio `a_storage_failure_is_retried_and_visible`, `a_newer_deployment_supersedes_one_not_yet_published`, `viewers_read_releases_but_cannot_release_or_deploy` |
| Connector bounds and errors | Runtime connector crate, `live::retries_are_capped_by_the_runtime`, `live::a_refusal_or_a_non_json_answer_is_not_retried`, `live::an_unreachable_service_falls_back_too`, `live::errors_never_carry_the_secret` |
| Breaker recovery | Runtime connector crate, `live::the_circuit_opens_after_repeated_failures` checks opening, suppression and the probe after cooldown |

Run Studio's full `cargo test --workspace --locked` suite against PostgreSQL without another
sqlx suite on that service. Run the Runtime connector crate with
`cargo test -p donka-connectors --features live --locked` for its real local HTTP fixtures.
These are distinct from the deployed Playwright evidence and do not replace the release
matrix or the remaining DNK-55 journeys.

DNK-53 validation (2026-10-21): 104 main Chromium cases and eight live authentication
rate-limit cases pass across all eight UI modes. A 24-case follow-up verifies completed
rejection submission, waits for the revoked token row after a fresh load and captures settled
panels with the page returned to the top. The final reports contain no failures, retries or
skips. All 32 feature captures were inspected; public evidence contains synthetic data and
token fingerprints, with credentials and raw reports kept private.

The publication regression reproduces a mixed live/latest environment response before the
snapshot fix and passes afterward, including the full 260-test PostgreSQL-backed Rust suite.
Rust formatting, strict Clippy and Studio/Runtime engine agreement (2.0.1) pass. Runtime's
connector crate passes all 22 tests with live HTTP fixtures and strict Clippy. Web formatting,
lint/types, 197 tests across 42 files, 950 matching catalog keys, both builds and all 360
Storybook browser checks pass. No API schema, migration or locked dependency changes are
required. The expanded three-engine release matrix remains a release gate.

Installation CI also exposed an immediate-recipient race: Mailpit could expose a password
link before the mail worker committed its token. The PostgreSQL regression above reproduces
the same HTTP 400 before the fix and passes afterward. Issuing and consuming the link now
share a transaction-scoped lock keyed by the token's hash; the recipient waits for delivery
to commit, while unrelated invalid tokens are still refused. Failed sends still roll back
their tokens, and expiry, replacement and one-use checks remain covered by the full suite.
An additional 24-case Chromium run against the corrected service passes project membership,
permission boundaries and separate-owner production approvals/rollback in all eight UI modes,
with no failures, retries or skips. The service was rebuilt after the full 260-test suite,
formatting, strict Clippy and engine-version checks passed.

## Record/explanation/audit integration boundaries

The DNK-54 browser journeys seed project graphs, saved versions, release snapshots, staging
deployment and caller tokens through the API. Invited viewer accounts are activated through
the API and sign in through the UI. Every record is produced by a real Runtime evaluation
and its asynchronous authenticated feed; no test inserts records directly into Studio.
The record journey generates 53 records to check the 50/3 pagination boundary. It changes the
editable draft after evaluation, then replays the original frozen release. Both successful
and failed connector records replay identically without another outbound service call.

Long JSON input exposed a page-width defect: automatic grid minimums expanded the record
cards beyond the viewport. The record view and its cards now allow shrinking, keeping
horizontal scrolling within the JSON panel. The browser assertion checks the full input is
present, the panel scrolls locally and the document fits the viewport.

The main Studio instance verifies explanations are absent and return 404 when disabled.
The enabled instance sends real HTTP requests to the controlled endpoint. Its captured body
must omit the owner's redacted name and the national ID marked personal data in the frozen
input contract, while retaining the record's case key and result. The viewer's language,
provider authentication and configured model are checked independently of the displayed
answer. A fresh page does not retain an explanation; another request calls the endpoint
again. Outage, refusal and malformed answers show recoverable errors. All five attempts
write audit events attributed to the viewer; none changes the editable decision draft.

Owners filter the actual viewed/replayed events by action and person, download a CSV with
the same filter, and check its contents. Viewers can read/replay records, but cannot read or
export audit events or change record settings; another project's record remains unavailable.
The controlled endpoint stores synthetic bodies and an authentication boolean, never secret
headers. It must stay within the disposable test installation.

The full Studio suite retains these separate PostgreSQL-backed checks in
`apps/app/tests/decision_log.rs` and `apps/app/tests/audit.rs`:

| Boundary | Exact integration journeys |
|---|---|
| Feed authentication/search/isolation | `the_feed_needs_a_live_token_for_its_environment`, `a_runtime_sends_records_that_members_search_open_and_replay`, `every_member_reads_the_log_and_other_projects_see_nothing` |
| Retention | `records_past_retention_are_purged_and_each_purge_is_audited` uses an injected clock and verifies the purge and audit events |
| Encryption and key rotation | `a_rotated_key_reads_old_records_and_reseal_moves_them_to_it` reads old/new encrypted records and invokes the reseal command's function against PostgreSQL; `re_sealing_is_the_only_change_a_record_accepts` checks immutability |
| Explanation permissions/redaction | `a_member_reads_an_explanation_without_the_redacted_fields`, `fields_the_contract_marks_as_personal_data_never_leave_studio`, `owners_list_the_redacted_fields` |
| Audit dates/access/immutability | `owners_filter_by_person_action_and_date`, `only_owners_read_the_audit_log`, `the_export_is_csv_with_the_same_filters`, `events_cannot_be_changed_or_deleted` |

These are handler/function integration checks, not browser waits for retention expiry or an
operating-system process restart with restored keys. The isolated backup/restore/upgrade
rehearsal remains DNK-50. Runtime's eight `decision_log::tests` separately execute real local
HTTP feed fixtures for batching/authentication, retry, refused-batch recovery, bounded queue,
shutdown flush, reference validation and trace handling. Run them with
`cargo test --locked --lib decision_log::tests` in the Runtime repository. The deployed
browser suite complements these checks; all three engines remain required before release.

DNK-54 validation (2026-10-21): all 128 main Chromium cases and eight separate live rate-limit
cases pass across EN/FR, light/dark and desktop/390 px, with no failures, retries or skips.
All 40 new feature screenshots were inspected. A focused eight-case run also passes the three
new journeys and the existing connector journey on desktop/light and mobile/dark after the
layout correction. Credentials and raw reports remain private.

Rust formatting, strict Clippy, all 260 PostgreSQL-backed workspace tests and Studio/Runtime
engine agreement (2.0.1) pass. Runtime's eight feed tests and 22 live connector tests pass,
with strict connector Clippy. Web formatting/lint/types, 197 tests across 42 files, 950 matching
catalog keys, both builds and all 360 Storybook browser checks pass. Effective Compose checks
verify the staging feed credential stays out of the other Runtimes and the enabled Studio
starts only under its explicit profile after bootstrap. No API schema, migration or locked
dependency changes are required. The expanded release gate is 384 main plus 24 security cases
across Chromium, Firefox and WebKit; it has not been executed for this story.

## Pack/onboarding/CLI integration boundaries

The packs journey imports the mobile-money catalogue pack through the UI. API fixtures add a
member, release, staging caller and real Runtime record to the source. The browser duplicates
the editable draft and a frozen release, exports that release and imports its downloaded zip
under a new project key. Independent API reads check graph content, saved passing scenario
results, copied record settings and the absence of source memberships, releases, deployments,
tokens and records. Editing the copy leaves the source unchanged. Invalid zip bytes and a
conflicting project key are refused through the UI without losing the entered project name.
The file round-trip uses another project in the same installation. Transfer between separate
installations remains an explicit part of DNK-50's isolated-install rehearsal.

The onboarding journey activates a new administrator through the invitation API, then signs
in through the UI. Checklist links lead through actual catalogue import, editor simulation,
release creation, staging deployment and caller-token creation. Independent API reads compare
the checklist with persisted progress, and the caller receives the expected real Runtime
result. A held real graph-script regression checks that Help's tour option stays disabled
and no tour opens while the lazy bundle remains unavailable, then verifies the actual graph
and automatic tour together after the script loads. The component regression separately
advances the tour timer past its delay while the page is not ready. The live editor keeps
native browser time: Monaco's input-latency measurements require real performance entries.
Tours can be skipped, replayed from Help, advanced by buttons or the keyboard and
closed with Escape. Keyboard replay uses the app's reduced-motion preference and waits for
rendering rather than racing the tour animation. Tour exits persist per person and survive
signing out and back in; another person's state is unchanged. Component tests separately
control the automatic-tour clock.

The CLI journey seeds two releases through the API, with staging deliberately on the older
one. The owner issues and revokes a CI token through the UI. The built, pinned CLI checks
`main`, `commit:`, `release:` and `env:staging` against real Studio. Downloads are independently
hashed; unpacked environment artifacts contain only the scoped Runtime-token hashes, while
release artifacts omit them. Each target supports unchanged detection and nested contract
pull. Form initialization respects EN/FR labels; matching and drifted forms report the
documented exit codes. Unpublished production, unsupported branches, another project and a
missing token are refused. Changing caller tokens creates a new environment commit even when
the release stays the same. A viewer cannot manage CI tokens; UI revocation immediately
prevents further CLI reads. Fixture accounts are API-activated and sign in through the UI.

On Linux with Node 22, bash/sh and jq, run the template harness after the main browser suite,
before restarting Studio with small sign-in limits:

```bash
node scripts/test-cli-templates.mjs
```

It uses `DONKA_E2E_BASE_URL`, the private admin credentials and `DONKA_E2E_CLI_DIR` above. It
creates a disposable project and actual staging publication, issues a scoped CI token, packs
the verified CLI with `npm pack` and executes the six checked-in GitHub/GitLab/Azure script
bodies with their declared environment/parameter expansion. Twelve checks cover download,
unchanged target, matching form and drift. They independently verify release/commit/checksum
outputs, failure exit codes and credential masking. The harness revokes its token, signs out
and removes its private temporary package, files and npm cache. It exercises the script bodies
locally, not GitLab/Azure hosted orchestration or their runner setup tasks. The retained CLI
suite additionally checks template edge cases against its controlled fake Studio.

CI pins CLI commit `32ddc1105f5a6e7755975f0055da875c523d2b9f`, installs its frozen dependencies,
runs all CLI checks and builds it before the Playwright journeys and template harness. The
ignored `.feature-cli` reference is excluded from Docker build contexts. CLI child processes
receive only OS essentials and their scoped token; administrator credentials are not inherited.
Raw output is captured privately and never printed on an assertion failure.

The full Studio suite retains these separate PostgreSQL-backed checks:

| Boundary | Exact integration journeys |
|---|---|
| Every catalogue pack and repeated imports | `every_pack_of_the_catalogue_imports_and_its_scenarios_pass`, `a_pack_imports_twice_as_independent_projects` in `apps/app/tests/packs.rs` |
| Import/export permissions and invalid content | `only_administrators_make_projects_from_packs`, `only_owners_export`, `a_broken_pack_file_is_refused_with_its_reason` |
| File round-trip and source selection | `an_exported_project_imports_in_another_installation`, `a_project_duplicates_from_its_drafts_or_a_release` |
| Checklist membership and persisted tours | `the_checklist_follows_what_happened_in_the_project`, `the_checklist_reads_only_the_users_own_projects`, `each_user_sees_a_tour_once_on_any_device` in `apps/app/tests/onboarding.rs` |

Despite its name, `an_exported_project_imports_in_another_installation` uses one `TestApp` and
database for export and import. It verifies the archive round-trip, not a second independent
installation. DNK-50 must exercise the separate-installation transfer before Phase 1 exits.

Pack parsing/zip safety and CLI checksum-tampering/extraction defenses also retain their unit
and controlled-service checks; a positive live download does not replace those negative tests.
Phase 1 still requires DNK-49 coverage/security gates, DNK-50 isolated backup/restore/upgrade
and the expanded 456-main/24-security three-engine release matrix.

DNK-55 validation (2026-10-22): one clean Linux Chromium run passes all 152 main
cases, followed by eight real authentication rate-limit cases, across EN/FR, light/dark and
desktop/390 px. Both final reports contain no failures, retries or skips. All 40 new viewport
captures were visually inspected. [PR #55](https://github.com/youmssi/donka/pull/55) records
the evidence. Credentials and raw reports remain private.

Rust formatting, strict Clippy, all 260 PostgreSQL-backed workspace tests and Studio/Runtime
engine agreement (2.0.1) pass. Web formatting/lint/types, 198 tests across 42 files, 950 matching
catalog keys, production/Storybook builds and all 360 component browser checks pass. The pinned
CLI passes its frozen install, formatting/lint/types/build and all 40 retained command/template
tests. All twelve packaged-template checks above pass against real Studio. The premature
editor tour was reproduced before the fix. The ready-state component regression fails on the
prior implementation and passes afterward; live held-script checks pass with native editor
timing. Automatic and manual tours now wait for page readiness. No API schema, migrations or
locked dependencies changed. DNK-49, DNK-50 and the expanded three-engine release matrix remain
required; this does not declare Phase 1 ready for a pilot.
