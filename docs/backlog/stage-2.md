# Stage 2 — assisted creation, Fieldkit and governance (stories)

Scope and exit gates are in [`docs/delivery-plan.md`](../delivery-plan.md#phase-2--assisted-creation-fieldkit-and-governance).
Stories here are **agreed candidates**: their final order, and the Fieldkit and AI-authoring
stories, are set at phase entry. Nothing here starts before the Phase 1 exit gate. Repos:
**S** = donka (Studio), **R** = donka-runtime, **C** = donka-cli, **K** = donka-scorecard, **Fieldkit** = fieldkit. Every
story also carries the standing criteria of Stage 1, including live browser verification.

Order agreed 2026-10-25 for these candidates: DNK-60, DNK-56, DNK-57, then DNK-58 once the
playground story exists. DNK-61 is a separate repository and runs in parallel. DNK-70 and
DNK-71 are agreed candidates without a fixed slot; DNK-72 is scoped with the Fieldkit story.
DNK-80, DNK-81 and DNK-82, recorded 2026-10-27 from the first bank pilot's requirements, follow
the Fieldkit story in that order.

Confirmed 2026-12-09 by the owner, at the planning of the Fieldkit story (ADR-009):
- Fieldkit is delivered in two parts. **Fieldkit Web** (DNK-93) comes first and serves the pilot:
  self-service and assisted modes, installed behind the DMZ or on the internal network only.
  **Fieldkit Terrain**, the offline field product of the baseline below, follows the pilot,
  when a customer needs it.
- Forms are drawn from the release published in Studio; nothing is configured twice.
- A `fieldkit-server` service in the `fieldkit` repository is the only part that calls the
  Runtime and Studio. Follow-up by analysts stays in Studio (DNK-81).
- No desktop executable (Tauri, Electron); a progressive web app at most.
- Confirmed 2026-12-10 (ADR-010): Fieldkit is usable on its own, like Tally, by organisations
  without Donka: forms from Fieldkit's editor, a JSON Schema file or a Donka release; responses to
  Fieldkit, a webhook or Donka; accounts, workspaces, a visual editor, a responses table and CSV
  export (DNK-95 to DNK-99). This work runs with DNK-93, before DNK-80.
- Confirmed 2026-12-10 (ADR-011): a portal per organisation on its own domain, hosted or
  installed; the Donka catalogue published from Studio; one question per screen (shadcn
  Questionnaire) or pages (TanStack Form groups); Fieldkit's own theme with the organisation's
  brand (DNK-99 to DNK-103).
- `fieldkit` is MIT-licensed.
- Fieldkit Web (DNK-93) starts now, in parallel with the last Phase 1 stories, as an owner
  exception to the Phase 1 exit gate; the other Phase 2 stories still wait for it. The order:
  DNK-93 with DNK-95 to DNK-103, DNK-80, DNK-81, DNK-82, then Fieldkit Terrain with DNK-72, DNK-58, the rest of
  DNK-56, and the assisted rule creation stories.

---

### DNK-60 — Sign in with the organisation's identity provider

**Type:** feature · **Repos:** S · **Dependencies:** DNK-59 · **Size:** M

#### Why
Banks manage joiners, leavers and their second-factor policy in one directory (Entra ID, AD FS,
Keycloak, Okta…). Separate Studio passwords escape that control and are the first finding of a
security review.

#### Decisions
Confirmed 2026-10-25 (moved from Phase 3): OpenID Connect authorization code flow with PKCE
through `openidconnect` (MIT). Studio stays the place where permissions are decided: the
provider proves who the person is and, optionally, which groups they belong to; Studio maps a
configured group to instance administrator. Project roles stay managed in Studio (global roles
remain Phase 3). No identity provider ships with Donka; CI tests against a Keycloak container,
which is also the documented choice for a customer without one. Local accounts remain for a
break-glass administrator with a second step (DNK-59).

Confirmed 2026-11-19: first provider sign-in links only an account already invited in Studio.
The provider does not provision new Studio accounts.

#### Acceptance criteria
- [x] Issuer, client, secret, scopes and the group claim come from `DONKA_OIDC_*` configuration; a wrong issuer fails at start
- [x] Sign-in through the provider opens an ordinary Studio session (same idle timeout, CSRF, sign-out); state, nonce and PKCE are checked
- [x] A person is matched by the provider's subject, not only by email; an email change at the provider does not create a second account
- [x] The configured group grants or removes instance administrator at each sign-in; the change is audited
- [x] Local password sign-in can be limited to named break-glass accounts
- [x] Provider errors show a generic message and are logged without tokens
- [x] Strings in English and French; integration tests against Keycloak and a live Playwright journey

#### Out of scope
SAML; mapping provider groups to project roles (Phase 3 global roles); SCIM provisioning.

---

### DNK-56 — See which past applicants a rule change swaps in or out

**Type:** feature · **Repos:** S · **Dependencies:** DNK-18, DNK-15 (merged) · **Size:** L

#### Why
Before approving a new cut-off or points table, a credit owner wants to know which past
applicants it would have accepted that were declined (swap-in), and the reverse (swap-out).
Today replay (DNK-18) runs one record against the release it ran; a change's impact is guessed
from a few test scenarios.

#### Decisions
Confirmed 2026-10-25:
- A new module `crates/analysis`, used only through the public APIs of the decision log and
  decisions, runs **analysis jobs** in the background: queued, bounded, cancellable, with
  progress, one at a time per project. It can be turned off by configuration. DNK-57 reuses it.
- Evaluation goes through `DecisionRuntime`; connector nodes answer from each record's trace
  (DNK-18), so no outside call is made.
- Results keep counts and the identifiers of changed records, never decrypted input. They are
  purged with the records they refer to.
- First shown in the production approval review: the release under review against what
  production decided. The playground view is DNK-58.
- The screen states what the analysis cannot say: past declines have no repayment history, so
  it measures volume and mix, not risk.

Confirmed 2026-11-19:
- A run reads at most 10,000 records; the limit is configurable.
- Only project owners may start and inspect a run.

#### Behaviour
| Where | Before | After |
|---|---|---|
| Production approval review | Diff of versions and contract | Swap-in/swap-out for a chosen period: outcome mix before and after, and an outcome-to-outcome table |

#### Acceptance criteria
- [x] An owner starts a run for a decision and period; it reports progress, can be cancelled, and a second run for the project waits
- [x] The result shows records compared, the outcome mix before and after and the outcome-to-outcome table; each changed cell lists its records
- [x] Records that cannot be compared (a connector call the original did not make, input the new contract rejects, an evaluation error, a time-dependent expression) are counted by reason, never dropped
- [x] Runs are bounded by configuration and audited with the number of records read; personal input stays encrypted at rest
- [x] Another project's members see nothing; an empty period shows an empty state
- [x] The table scrolls inside its area at 390 px; strings in English and French; tests cover each criterion above

#### Out of scope
Risk impact (needs repayment outcomes, a later candidate); the playground view (DNK-58);
Runtime traffic splitting.

---

### DNK-57 — Watch the decision mix and population stability

**Type:** feature · **Repos:** S · **Dependencies:** DNK-56 · **Size:** M

#### Why
A scorecard tuned on last year's applicants silently degrades when the population changes. The
decision log already holds every production input and output, so the shift can be shown months
before losses do, without new data from the customer.

#### Decisions
Confirmed 2026-10-25:
- First the **decision mix** over time (share of each outcome per week), readable by the business.
- Then stability in the terms risk teams use: **SSI/PSI** on a numeric output the owner picks
  (usually the score), and **CSI** per contract input, between a reference and a recent period.
- Computed as analysis jobs (DNK-56), on demand or on a configured schedule, and kept as dated
  snapshots; nothing decrypted is stored.
- Thresholds come from configuration; 0.1 and 0.25 are the documented defaults.
- Bins with fewer than a configured number of records are hidden, so a person cannot be
  singled out.

Confirmed 2026-11-27:
- A breach emails the project owners through the existing approval email outbox, configurable
  and **off by default**, so no installation starts sending mail on upgrade. An owner is mailed
  once when a measure crosses into breach, not on every snapshot, so an expected drift does not
  become a recurring alert.
- Snapshots run **on demand**. Webhooks remain a later candidate and will sit alongside the
  email rather than replace it.

Amended 2026-11-27, during implementation: the **configured schedule is deferred** and is not
part of this story. A scheduled pass has no user, but `Access` proves a real user's membership
and is constructed only by the project crate; there is no system actor in Studio. The stability
pass cannot avoid it the way `purge` and `publish_due` do, because it calls the decision log's
aggregate read, which is access-scoped by design since it decrypts personal data. The three ways
round it were to run the pass as a real owner, which puts an action in the audit log that the
person did not take; to add a background `Access`, which weakens that invariant in the one module
that decrypts personal data; or to defer. The owner chose to defer. Raise the system actor as its
own story: webhooks, scheduled reports and DNK-58 will each need it.

#### Acceptance criteria
- [x] The decision mix shows each outcome's share per week for a chosen period
- [x] A measure crossing into breach emails the project owners once while alerts are configured on, and nothing is sent while they are off
- [x] SSI on the chosen output and CSI per input use configured bins for numbers and the values for enums; a period with too few records says so instead of showing a value
- [x] Small bins are suppressed; personal fields show only aggregated bins
- [x] Each snapshot records its periods, bins and thresholds; project isolation matches the decision log; viewing is audited
- [x] Strings in English and French; tests cover each criterion above, including the PSI arithmetic against a worked example

#### Out of scope
Default rate, Gini or KS in production (need repayment outcomes); automatic rule changes.

---

### DNK-58 — Swap-in and swap-out in the playground

**Type:** feature · **Repos:** S · **Dependencies:** DNK-56 and the Phase 2 playground story · **Size:** S

#### Why
An owner reviewing a proposed diff in the playground should see its impact on real past
decisions before accepting it, not only after a release is requested.

#### Acceptance criteria
- [x] A proposed or edited draft can be run against recorded decisions with the DNK-56 job, from the playground
- [x] The result sits next to the diff, with the same limits, audit and wording as DNK-56
- [x] Strings in English and French; tests cover each criterion above

Built 2026-12-24: `POST /projects/{id}/analysis` takes the decision as the playground has it and
runs the DNK-56 job on production's release with that one decision replaced, against what
production decided; owners only, the same record limit, the same `analysis.run_started` and
`analysis.run_completed` audit (marked `source: draft`), and the draft is not stored. The
playground's *Past decisions* section runs the editor's draft or the proposal beside it and shows
the approval's result view, worded the same (`apps/app/tests/analysis.rs`,
`playground-analysis.test.tsx`).

---

### DNK-61 — Build a statistical scorecard as a Donka pack

**Type:** feature · **Repos:** K (new, open source) · **Dependencies:** DNK-43 (merged) · **Size:** L

#### Why
Lenders with enough repayment history want a statistical scorecard rather than expert points,
and their data scientists work in Python. Without a bridge, the model is rebuilt by hand in
Studio and nobody can prove the two give the same score.

#### Decisions
Confirmed 2026-10-25:
- Separate repository `donka-scorecard`, **Apache-2.0**, Python 3.11+. Training data never
  enters Studio; the only link is pack format v1.
- One binning engine: **optbinning** (Apache-2.0), pinned and behind a thin internal layer.
  scorecardpy and toad are not dependencies; an independent WoE/IV computation in the tests
  checks the arithmetic.
- A versioned configuration file drives a run: target definition, observation and
  performance windows, characteristics, monotonic and minimum-bin constraints, special values
  and the points scaling (base points, odds, points to double the odds).
- Validation is reported, not assumed: out-of-time sample, Gini, KS and stability.

#### Acceptance criteria
- [x] `donka-scorecard build <config>` writes a pack in format v1: points tables per characteristic (missing and special bins included), the score, bands and decision, the input contract, guides EN/FR
- [x] The pack's scenarios are real sample rows with the score computed in Python; importing the pack in Studio runs them and they all pass
- [x] A model report states the target, windows, sample sizes, bins, WoE/IV, out-of-time Gini/KS and the known limits (accepted-only bias, small samples)
- [x] A run with too few bad outcomes for the configured minimum stops with a clear message
- [x] The same configuration and data give the same pack
- [x] Tests, CI, licence and contribution files are in place; the README explains the Studio import

#### Out of scope
Reject inference (documented as a limitation); machine-learning models other than the
scorecard; uploading to Studio directly (import through DNK-43).

---

### DNK-70 — Evaluate a portfolio in one request

**Type:** feature · **Repos:** R, S · **Dependencies:** DNK-18 (merged) · **Size:** M

#### Why
Banks re-score whole portfolios: monthly limit reviews, campaigns, a policy change applied to
existing customers. Calling the Runtime once per customer from a script is slow and leaves no
grouped trace.

#### Decisions
Confirmed 2026-10-25 as a Phase 2 candidate: a batch endpoint on the Runtime evaluating many
inputs against one release, each logged as an ordinary record with a shared batch reference.

#### Acceptance criteria
- [x] One request evaluates up to a configured number of inputs and returns each result or error in order
- [x] Each evaluation is recorded in the decision log with its own reference and the batch's
- [x] Contract validation, connectors, rate limits and tokens apply per evaluation as for single calls
- [x] Studio's decision log filters by batch; tests cover limits, partial failures and isolation

---

### DNK-71 — Keep protected characteristics out of decisions

**Type:** feature · **Repos:** S · **Dependencies:** DNK-37 (merged) · **Size:** S

#### Why
Fair-lending rules forbid deciding on characteristics such as sex, religion or ethnicity, and
supervisors increasingly ask lenders to show it. Today nothing stops a rule from reading them.

#### Decisions
Confirmed 2026-10-25 as a Phase 2 candidate: the input contract marks a field as protected,
next to the existing personal-data flag. Using a protected field in a rule warns at save and
blocks the production approval unless an owner records a justification.

#### Acceptance criteria
- [x] Contract fields can be marked protected; the mark is visible in the editor and the contract diff
- [x] Saving a decision that reads a protected field warns, naming the node and field
- [x] Requesting production for such a release requires a recorded justification, shown in the approval and the audit log
- [x] Packs ship with their protected fields marked; tests cover each rule above

---

### Fieldkit baseline (input to the Phase 2 Fieldkit story)

Agreed 2026-10-25: field-collection tools such as KoboToolbox and ODK set the expected baseline.
The Fieldkit story is written to meet it, then to add what only Fieldkit does:

- offline first, with synchronisation, retries and conflict handling when two agents edit
  the same application;
- GPS location, photos and signatures captured with the form;
- data encrypted on the device, wiped on sign-out or remote revocation;
- form versions, with submissions kept against the version that produced them;
- English and French forms from the contract's labels;
- agents, teams and devices managed by an administrator;
- **the decision on the device**: the published release evaluated locally through the engine's
  WebAssembly build, then confirmed by the Runtime on synchronisation.

---

### DNK-72 — Fieldkit on its own, and with XLSForm

**Type:** feature · **Repos:** Fieldkit · **Dependencies:** DNK-95, DNK-97 · **Size:** M

#### Why
Field teams in Africa largely collect with KoboToolbox and ODK, which use XLSForm. Fieldkit
reaches beyond Donka customers if it runs without Studio and speaks that format.

#### Decisions
Confirmed 2026-10-25 as a Phase 2 candidate, its scope set with the Fieldkit story at phase
entry: a standalone mode (forms from a JSON Schema contract, submissions to a webhook) and
XLSForm import and export. Amended 2026-12-10 (ADR-010): the standalone mode moved to DNK-95;
this story keeps XLSForm.

#### Acceptance criteria
- [x] An XLSForm imports into a Fieldkit form, and a Fieldkit form exports to XLSForm; unsupported constructs are listed, never dropped silently
- [x] With Studio, the same form still decides through the published release

---

### DNK-78 — Policies that take effect on a date

**Type:** feature · **Repos:** S, R · **Dependencies:** DNK-14, DNK-15 (merged) · **Size:** M

#### Why
Banks publish credit policies effective from a set date and time. Today someone must deploy
at that moment.

#### Decisions
Confirmed 2026-11-28 (Runtime) and 2026-11-30 (Studio):
- **The switch lands on a refresh tick**, within one `POLL_INTERVAL` of the instant (5 s by
  default). A timer per project would be tighter, but every instance would hold its own and they
  drift apart on a cluster; this way each reaches the same conclusion from its own clock.
- **A Runtime holding only a release not yet in force serves nothing for that project.** A policy
  the bank said is not yet in force must never decide a real case, and an instance that applied
  it early is the failure this story exists to prevent.
- **Cancelling is a deployment**: the release in force is published again with no date, which is
  what the Runtime reads to drop what it holds. No second field, and no state a Runtime must be
  taught to ignore.
- **Production only.** An effective date is about what decides real cases; staging keeps
  deploying immediately, which is what it is for.
- **The date is set on the approval request**, so the second owner approves the release and its
  date together. The effective date is a policy decision, not a deployment detail.
- **Studio shows it as in force at the instant, by its own clock**, and says on the page that the
  switch itself is the Runtime's, so an operator knows where to look if one is down.
- The schedule lives in `.config/project.json` as `release.effectiveAt`. A second object
  (`<environment>/<project-key>@next`) was rejected: providers discover projects by listing the
  store, so an older Runtime would serve the future policy as its own project under a guessable
  key.

#### Acceptance criteria
- [x] An approved release can be scheduled for an environment at a date and time with its time zone
- [x] The Runtime switches at that time from the artifact it already holds, so a Studio outage does not delay it; the artifact format gains the schedule additively and the Runtime ships first
- [x] Scheduled, cancelled and applied changes are audited and visible on the environment

---

### DNK-79 — The rules as a document for auditors

**Type:** feature · **Repos:** S · **Dependencies:** DNK-15 (merged) · **Size:** M

#### Why
Internal audit and supervisors ask for the policy in force as a document, with who changed and
approved it. The data exists; the document does not.

#### Decisions
Confirmed 2026-11-28:
- **Tables and expressions are rendered; every other node kind is named, never dropped.** A
  decision table reads as its rows with their inputs, outputs and hit policy, an expression as
  its text, and the contract as a field list. A switch, function, custom node or connector is
  listed by name and type with a line saying its content is not rendered, because an audit
  document that silently omits part of the policy is worse than one that says what it leaves out.
- **Any project member may export it.** The document describes the rules in force, not personal
  data, and a viewer can already read the decisions, the version history and the approvals on
  screen. The export is audited whoever makes it.
- **Any release exports**, and the document states where it is live now, or that it is not live
  anywhere. Audit asks about the policy in force on a past date as often as the current one.
- The layout is the one DNK-75 introduced, moved into `crates/shared` so both documents share a
  single implementation rather than two that drift.

#### Acceptance criteria
- [x] A release exports as a PDF (EN/FR): decisions, tables, expressions and contract in readable form, with version history, approvals and test results
- [x] The export is audited and states the release, environment and date it describes

---

### DNK-93 — Fieldkit Web: a form drawn from the published release

**Type:** feature · **Repos:** Fieldkit, S · **Dependencies:** DNK-37 (merged), DNK-44 (merged) · **Size:** L

#### Why
A bank publishes a credit product in Studio and wants applicants, or its branch staff with a
client in front of them, to answer the product's questionnaire at once, without building or
configuring a form a second time. Today the contract exists but nothing draws a form from it
outside Studio.

#### Decisions
Confirmed 2026-12-09 (ADR-009): one Fieldkit Web product with a self-service mode and an
assisted mode; installed behind the bank's DMZ or on its internal network only; the form comes
from the published release's input contract, with a presentation block defined in Studio;
`fieldkit-server` alone calls the Runtime and one Studio route; follow-up stays in Studio; no
desktop build; MIT. The `fieldkit` repository follows the playbook from its first commit.

#### Acceptance criteria
- [x] Choosing a product shows its questionnaire drawn from the published release's contract: labels and help in English and French, allowed values, required fields and validation identical to the Runtime's; no form is configured outside Studio
- [x] Studio defines, next to the contract and published with the release, the order of questions in steps, a label per allowed value in English and French and the wording of each result; a rule change publishes a new form (the bank's name and colours are set in Fieldkit, DNK-100)
- [x] The self-service mode needs no account, accepts no file, identity or account number, shows one step at a time with progress, keeps answers across a lost connection, and reads well at 390 px
- [x] The assisted mode requires a signed-in agent with a second sign-in step; the agent fills the same form with the client and opens the request in Studio
- [x] `fieldkit-server` holds the Runtime token, limits requests, rejects automated submissions, issues the reference code and records consent; the browser never reaches the Runtime or Studio, and only its two calls cross into the internal zone
- [x] Each request reaches Studio's dedicated route with the answers, the release version and the decision reference; a Runtime or Studio outage keeps the answers and shows a clear message
- [x] Installed on the internal network only, the self-service mode is off and the assisted mode works from a branch browser; the deployment guide shows both network layouts
- [x] Signed image, SBOM and provenance like Studio and the Runtime; CI with format, lint, types, tests, audit and live browser journeys in EN/FR, light/dark, desktop and 390 px

Amended 2026-12-10 (ADR-010): Fieldkit also stands alone; forms without Donka, accounts, the
editor, responses and sharing are DNK-95 to DNK-99. The form uses shadcn/ui components and
TanStack Form field validation as published, reused from Studio where Studio has them.

Amended 2026-12-10 (product owner):
- **Brand:** the bank's name, logo and colours are set in Fieldkit by the workspace's owner,
  with a preview (DNK-100); Studio publishes only the presentation that belongs to the decision
  (steps, value labels, result wording).
- **Studio's intake route:** `fieldkit-server` calls it with a Fieldkit token issued in Studio.
  Studio stores each request with its answers, the release version, the decision reference and
  the consent given. The agent's "open in Studio" link points to that request; the queue
  screens to follow requests up come with DNK-81.
- **Assisted mode:** an agent signs in to Fieldkit with a second step before filling a form
  with a client.

#### Out of scope
The offline field product (Fieldkit Terrain), XLSForm (DNK-72), Fieldkit's own editor and
responses (DNK-95 to DNK-99), analyst screens for Donka requests in Fieldkit, desktop or
app-store builds.

---

### DNK-95 — Fieldkit forms without Donka: sources and destinations

**Type:** feature · **Repos:** Fieldkit · **Dependencies:** DNK-93 (core, form, server merged) · **Size:** M

#### Why
An organisation without Donka wants to publish a questionnaire and receive the answers. Fieldkit
draws forms only from a Donka release and sends answers only to the Runtime today.

#### Decisions
Confirmed 2026-12-10 (ADR-010): a form has one source (Fieldkit form, JSON Schema file, Donka
release) and one or more destinations (Fieldkit's store, a signed webhook, Donka). The form
definition stays draft-07 JSON Schema with `x-donka` hints.

#### Acceptance criteria
- [x] `fieldkit-server` serves a form from a JSON Schema file with no Runtime configured; the same checks run in the browser and on the server
- [x] A submission goes to a configured webhook, signed with HMAC-SHA256 over the body and a timestamp; failed deliveries are retried with backoff and visible in the log
- [x] Donka stays a source and a destination: a Donka form still decides through the published release, unchanged
- [x] A form without a result block thanks the respondent and shows the reference code
- [x] Core, form and server packages no longer assume Donka in their names, configuration or messages; Donka-specific code sits behind the Donka source and destination

#### Out of scope
XLSForm (DNK-72); the editor (DNK-97).

---

### DNK-96 — Fieldkit accounts and workspaces

**Type:** feature · **Repos:** Fieldkit · **Dependencies:** DNK-95 · **Size:** M

#### Why
A form owner needs to sign in, keep their forms and share them with colleagues.

#### Decisions
Confirmed 2026-12-10 (ADR-010): email and password or OpenID Connect; workspaces with owners and
editors; PostgreSQL; respondents never need an account. Sessions and CSRF follow Studio's ADR-007; amended by ADR-012 (Better Auth).

#### Acceptance criteria
- [x] Sign up, sign in, sign out, password reset by email; passwords hashed with Argon2id; sign-in attempts limited
- [x] OpenID Connect sign-in from `FIELDKIT_OIDC_*` configuration, matched by subject
- [x] A workspace has owners and editors; an owner invites, changes roles and removes members; every change is audited
- [x] Without a database configured, `fieldkit-server` keeps serving Donka and file forms and offers no sign-in
- [x] Strings in English and French; live browser journeys for sign-up, invitation and sign-out

---

### DNK-97 — Build a form in Fieldkit's visual editor

**Type:** feature · **Repos:** Fieldkit · **Dependencies:** DNK-96 · **Size:** L

#### Why
Organisations without Donka must build forms without writing JSON Schema, as they do in Tally.

#### Decisions
Confirmed 2026-12-10 (ADR-010): questions dragged into order and pages with dnd-kit; shadcn/ui
components; the saved form is a draft-07 JSON Schema with `x-donka` hints, so the same form
renders it. A Donka release opens read-only.

#### Acceptance criteria
- [x] Add, edit, duplicate, delete and reorder questions by drag and drop and by keyboard; group them into pages
- [x] Question types: short and long text, number, email, date, yes/no, single choice, multiple choice; required flag, limits, help, labels in English and French
- [x] A live preview shows the form as a respondent sees it, at desktop width and at 390 px
- [x] Publishing creates a version; drafts never reach respondents; a published form's link and embed snippet are shown
- [x] Result wording per outcome, title and theme colours are set in the editor for Fieldkit forms
- [x] Unsaved changes survive a reload; every action is reachable by keyboard and announced to screen readers

---

### DNK-98 — Read a form's responses and export them

**Type:** feature · **Repos:** Fieldkit · **Dependencies:** DNK-96 · **Size:** M

#### Why
A form owner needs to read what respondents sent and take it elsewhere.

#### Decisions
Confirmed 2026-12-10 (ADR-010): Fieldkit stores responses for its own forms only; Donka forms are
followed up in Studio.

#### Acceptance criteria
- [x] A table lists responses with the form version, date and reference; columns follow the questions; filter by date and search by reference
- [x] One response opens in full; it can be deleted, and the deletion is audited
- [x] CSV export of all or filtered responses, UTF-8 with a header row, formulas neutralised
- [x] Each form sets a retention period; older responses are deleted automatically
- [x] Reading and exporting responses is audited with who and when

---

### DNK-99 — A portal on the organisation's own domain

**Type:** feature · **Repos:** Fieldkit · **Dependencies:** DNK-95, DNK-100, DNK-103 · **Size:** L

#### Why
A bank wants one address on its own domain where a visitor picks a product and answers its
questionnaire, with nothing to build or deploy beyond pointing the domain at Fieldkit.

#### Decisions
Confirmed 2026-12-10 (ADR-011): a portal per organisation; hosted and self-installed alike;
pointing the domain is enough.

Amended 2026-12-10 (product owner): hosted domains run behind Caddy with on-demand TLS. Fieldkit
records the domains an owner adds, checks each one's DNS TXT proof, and answers Caddy's `ask`
endpoint, so a certificate is issued only for a proven domain.

#### Acceptance criteria
- [x] The portal shows the organisation's logo, headline, sections and a card per form; a card opens the form's page (what is asked, what is not, consent), then the questions, a summary to review and edit, and the result or a thank-you with the reference
- [x] A Donka portal is configured by naming a Donka project: every published decision with a catalogue entry appears, in its section and order; a newly published product appears without restarting Fieldkit
- [x] Fieldkit serves the portal whose domain the request names; an unknown domain gets a plain "not found" page
- [x] Hosted: an owner adds a domain, proves it with a DNS TXT record, and Fieldkit obtains and renews its certificate; installed: `FIELDKIT_PUBLIC_HOSTS` maps domains to portals behind the organisation's proxy
- [x] Each form keeps a direct link and a QR code; an embed snippet shows it in an iframe that resizes to its content, limited to the sites listed per form with `frame-ancestors`
- [x] A form can be closed, which shows a closing message instead of the questions
- [x] Live browser journeys at 390 px and desktop, EN/FR, light/dark: portal, product page, questions, review, result

---

### DNK-100 — Fieldkit's own theme, and the organisation's brand

**Type:** feature · **Repos:** Fieldkit · **Dependencies:** DNK-93 · **Size:** M

#### Why
Fieldkit is a product of its own; it should not look like Donka Studio, and each organisation
wants its portal in its colours.

#### Decisions
Confirmed 2026-12-10 (ADR-011): Fieldkit's own shadcn style and palette; an organisation sets
logo, main colour, font, corner radius and light or dark; contrast is checked.

#### Acceptance criteria
- [x] Fieldkit has its own shadcn style and palette, chosen from shadcn's current styles, light and dark
- [x] An organisation's brand (logo, main colour, font from a short list, radius, light/dark/device) becomes the theme's CSS variables, served by the server; no build per organisation
- [x] A main colour whose text contrast is below WCAG AA is refused with the reason, or paired with a readable foreground
- [x] The brand applies to the portal, the forms and the result; a preview shows it before saving

---

### DNK-101 — One question per screen, or pages of questions

**Type:** feature · **Repos:** Fieldkit · **Dependencies:** DNK-93 · **Size:** M

#### Why
On a phone, one question per screen is faster and clearer for the public; a branch agent typing
quickly prefers pages of several questions.

#### Decisions
Confirmed 2026-12-10 (ADR-011): shadcn's Questionnaire for one question per screen, TanStack Form
1.33.6 form groups for pages; the owner chooses per form; the same contract and checks.
The owner's choice travels in the contract as `x-donka.form.layout` (`docs/artifact-format.md`),
so a form built in Fieldkit's editor or published by Studio carries it; a form listed in
`FIELDKIT_FORMS` may set it there.

#### Acceptance criteria
- [x] One question per screen uses shadcn's Questionnaire (Radix): choices, typed answers (number, date, email, phone), progress, keyboard shortcuts, skip for optional questions, resume after a reload
- [x] Pages use TanStack Form form groups; each page validates on its own before the next opens
- [x] Both read the same contract and show the contract's checks as errors in the respondent's language; no hand-written step logic remains
- [x] The default is one question per screen for the public and pages for the assisted mode; the form's owner can change it

---

### DNK-102 — Questions that depend on an earlier answer

**Type:** feature · **Repos:** S, R, Fieldkit · **Dependencies:** DNK-37 (merged) · **Size:** M

#### Why
Some questions apply only to some applicants: years with the bank only for existing clients,
company size only for businesses.

#### Decisions
Confirmed 2026-12-10 (ADR-011): `x-donka.when` on a field (`{ "field": "client", "equals": true }`
or `"in": [...]`); Studio writes the matching draft-07 `if`/`then` so the Runtime requires the
field only when it applies. Whether an applicant is a client is an answer the rules use.

#### Acceptance criteria
- [x] Studio's contract editor sets a field's condition; the published contract carries `x-donka.when` and the matching `if`/`then`
- [x] The Runtime refuses a request missing a field whose condition holds, and accepts it when the condition does not hold
- [x] Fieldkit shows a question only when its condition holds, leaves its answer out otherwise, and checks it only when shown
- [x] `docs/artifact-format.md` documents `x-donka.when`; older readers ignore it

---

### DNK-103 — Publish a product catalogue from Studio

**Type:** feature · **Repos:** S, Fieldkit · **Dependencies:** DNK-93 · **Size:** S

#### Why
The bank decides in Studio which products it offers and to whom; the portal should follow without
a second configuration.

#### Decisions
Confirmed 2026-12-10 (ADR-011): the catalogue entry is set on each decision's form in Studio and
published with the release (`x-donka.form.catalogue`: section, order, summary, duration, in
English and French). A Fieldkit form's entry is set in Fieldkit's editor.

#### Acceptance criteria
- [x] Studio sets, per decision, whether it appears in the portal, its section (for example Individuals, Businesses), order, summary and expected duration in EN/FR; the entry is published with the release and covered by its approval
- [x] Fieldkit lists a Donka project's catalogue from the Runtime's rules document, grouped by section and ordered
- [x] `docs/artifact-format.md` documents `x-donka.form.catalogue`; older readers ignore it

---

### DNK-80 — Pre-qualification on the lender's website, without documents

**Type:** feature · **Repos:** Fieldkit, S, R · **Dependencies:** DNK-93, DNK-37 (merged) · **Size:** L

#### Why
The first bank pilot (Afriland First Bank Guinée, project "Niami") wants applicants to learn
in a minute whether they are likely eligible, instead of after several branch visits. Asking
anonymous visitors for identity documents online raises fraud, consent and retention risks the
bank does not want, so the portal collects declarations only and the branch verifies them.

#### Decisions
Recorded 2026-10-27 from the pilot requirements (cahier des charges v3.0, PQ-01 to PQ-10,
SE-01, SE-02, DO-03). Phase 2, in the agreed order; not pulled into Phase 1. Built 2026-12-20:
the call-back number goes from Fieldkit straight to Studio's intake route
(`POST /api/v1/intake/callbacks`), one per request within 24 hours of the result, sealed with
the answers, and erased after `DONKA_INTAKE_CALLBACK_DAYS` (30 by default) unless a file is
opened on the request (DNK-81 opens files). The indicative cost is one more output field the
release names (`x-donka.form.result.cost`), never shown with an unfavourable result.

#### Acceptance criteria
- [x] A public Fieldkit form, per product, renders from the release's input contract with band answers and conditional questions; it accepts no file upload and no identity or account number
- [x] The result is favourable, to review or unfavourable, labelled non-binding, with the documents to bring and an optional indicative cost
- [x] An unfavourable result is worded neutrally; a reason flagged as confidential in the contract (for example anti-money-laundering) is never shown
- [x] Each submission gets a reference code; a phone number for a call back is stored only after explicit, timestamped consent and is erased after a configurable delay when no file is opened
- [x] The public form runs in an exposed zone separate from Studio and the Runtime's internal API, with request limits and bot protection; a deployment guide shows the network layout

---

### DNK-81 — Branch staff see and follow up pre-qualified requests

**Type:** feature · **Repos:** S · **Dependencies:** DNK-80 · **Size:** M

#### Why
Pre-qualification only helps if an account officer calls the applicant back quickly. The bank
needs a live list of requests, who owns each one and how long it has waited. This is the first
slice of the Phase 3 Case Tracker, limited to intake.

#### Decisions
Recorded 2026-10-27 from the pilot requirements (CA-01 to CA-05, CA-10, NO-01). Phase 2.
Analysis, committee, minutes and disbursement stay in the bank's existing process. Built
2026-12-21: "real time" is a list that refreshes every 15 seconds; calls log an outcome and the
next appointment with no free text, so no personal data is stored in clear; the target delay is
`DONKA_INTAKE_CONTACT_HOURS` (24 by default). Studio takes the result and branch with each
request; Fieldkit sends them in its own change.

#### Acceptance criteria
- [x] Staff see pre-qualified requests in real time, filtered by product, branch, result, status and age
- [x] A request is assigned manually or by a configurable rule (branch, product), and each call is logged with date, outcome and next appointment
- [x] Statuses are pre-qualified, contacted, in verification, complete and sent on, abandoned, not eligible
- [x] Requests not contacted within the target delay are flagged and the owner is emailed

---

### DNK-82 — Verified evaluation and declared-versus-verified gaps

**Type:** feature · **Repos:** S, R · **Dependencies:** DNK-81, DNK-63 · **Size:** M

#### Why
At the branch the officer checks documents and core banking data. The decision must run again on
verified values, and any gap with what the applicant declared online is a fraud and quality
signal the bank wants to keep.

#### Decisions
Recorded 2026-10-27 from the pilot requirements (CA-06 to CA-09, CR-01, CR-02, AV-03). Phase 2.
Built 2026-12-25 ([ADR-014](../adr/014-verification-through-the-runtime.md), proposed): Studio asks
the request's environment's Runtime for the lookup, the screening and the verified evaluation,
with a token it issues when an owner saves a product's settings, so every connector call stays in
the Runtime. The lookup and the screening are decisions of the project; the screening answers
`hit: true` on a match. The gap is in percent of the declared number (10 by default); any other
value that differs counts as a gap. What was verified is sealed with the request. Guide:
[verification.md](../verification.md).

#### Acceptance criteria
- [x] The officer finds a customer in the core banking system by customer number and the known fields prefill
- [x] A product checklist records each document with its expiry date
- [x] The release evaluates the verified values; declared and verified values show side by side and gaps above a configurable threshold send the request to review
- [x] A screening step (sanctions, politically exposed persons) through the bank's connector runs before the evaluation; a hit blocks it and routes to compliance without telling the applicant
- [x] An override needs a reason and, when configured, a second person
- [x] A pre-assessment sheet (data, result per criterion, release, documents) exports to PDF

---

## Launch: current PostgreSQL, live demo and public opening

Agreed with the owner on 2026-12-13. No installation exists yet, so these stories change defaults
without migrating anyone's data.

### DNK-104 — PostgreSQL 18, and a major upgrade in one command

**Type:** infra · **Repos:** S, Fieldkit, docs · **Dependencies:** none · **Size:** M

#### Why
Donka starts on the PostgreSQL 16 of its first design. Newer majors bring what a decision log
uses: asynchronous reads for scans and replays, skip scans on multi-column indexes, native
`uuidv7()` time-ordered keys, and planner statistics kept across `pg_upgrade`. Moving later, with
customers' data, is a project; moving now is a default. The next major must then be routine.

#### Decisions
Confirmed 2026-12-13: move every Donka database to **PostgreSQL 18** now, the default of managed
providers such as Neon and patched since its release. PostgreSQL 19 (released 2026-11-19) is
adopted from its second patch release through the upgrade this story builds, which also proves
it. A customer's own PostgreSQL (`DATABASE_URL`) must be the supported major.

#### Acceptance criteria
- [x] The installation's compose, the development compose, CI, the live tests, the install and upgrade checks, the offline bundle and the documentation use PostgreSQL 18; every suite passes on it
- [x] Studio and Fieldkit refuse to start on an unsupported PostgreSQL major, naming the found and supported versions; `donka-admin doctor` reports the major in use
- [x] The newer features are used where a measurement shows a gain (DNK-67 run before and after: decision log search, replay, retention purge); results are published, and a feature without gain is not adopted
- [x] One command moves a bundled database to the next supported major: backup first, upgrade, check, and a documented return to the backup; CI rehearses it on a populated database
- [x] A scheduled CI job runs the suites on the newest PostgreSQL major, so the next move is known to work before it is proposed

---

### DNK-105 — A live demo of every Donka product, connected

**Type:** infra · **Repos:** S, R, Fieldkit, docs · **Dependencies:** DNK-104, DNK-64 · **Size:** L

#### Why
Experts, banks and launch visitors should try Studio, the Runtime and Fieldkit working together,
without installing anything.

#### Decisions
Confirmed 2026-12-13: Studio, the Runtime and Fieldkit each run on a free Koyeb instance, each in
its own account held by its owner, who gives the Donka owner access; Render is the fallback.
The database is Neon (PostgreSQL 18), releases are stored in Cloudflare R2, the sites and the
documentation are on Vercel. Secrets are entered by the owner in each platform, never in a
repository or a chat. Free instances sleep when idle, so the demo says so; installations on a
customer's own servers never show that notice.

#### Acceptance criteria
- [ ] Studio, the Runtime and Fieldkit run from the published signed images; Studio publishes releases to R2, the Runtime loads them, Fieldkit sends a request to the Runtime and the decision is recorded in Studio
- [ ] A scripted check runs that journey against the live addresses after every deployment and reports which link failed
- [x] A setting, off by default, marks an instance as hosted on a free plan: only then does the product show that it may need a minute to wake up
- [ ] A wake page on Vercel, which never sleeps, wakes the services, shows their progress and sends the visitor on when they answer
- [ ] The demo holds fictional data only, signs visitors into a demo account without sign-up, and is reset every night
- [ ] Each service's memory use and wake-up time are measured on its 512 MB instance and published
- [x] A runbook covers the accounts and who holds them, the variables of each service, deploying a new version, rotating secrets and resetting the demo

---

### DNK-106 — Documentation and READMEs at the standard of the product

**Type:** docs · **Repos:** S, R, CLI, Fieldkit, docs · **Dependencies:** none · **Size:** M

#### Why
The documentation and the READMEs are the first thing an expert reads; each must match the
released product exactly.

#### Acceptance criteria
- [ ] Each repository's README says what the product is, shows it, gives a quick start that works copied against the latest release, and links to the documentation, the licence and the security policy, with CI, release and Scorecard badges
- [ ] Every page of the documentation site is checked against the published releases: its commands run, outdated content is fixed, in English and French
- [x] The "Get started" and "Integrate" sections of DNK-66 are complete
- [x] Links are checked in CI in every repository — Studio (#212), the Runtime, the CLI, Fieldkit and the documentation site, with a weekly check of outside links
- [ ] The documentation site is deployed on Vercel from the tagged releases

Status 2026-12-25: every README (Studio, the Runtime, the CLI, Fieldkit, the documentation site
and the scorecard) says what the product is and links to the documentation, the licence and the
security policy, with CI and release badges; the Scorecard badge and its weekly analysis run in
the public repositories (donka-docs#17, donka-scorecard#3). Still open: Fieldkit's Scorecard badge
once its repository is public, the documentation site's content licence, the quick starts and
pages checked against a published release, and the Vercel deployment, which wait on the release
and the owner.

---

### DNK-107 — Public opening

**Type:** launch · **Repos:** all · **Dependencies:** DNK-105, DNK-106, the landing pages · **Size:** M

#### Why
The opening gathers stars, reviews and expert feedback; it happens once, so it must land on a day
with an audience and a product ready to be tried.

#### Decisions
Proposed 2026-12-13, to confirm: a Tuesday, the day with the most traffic and comments on
Product Hunt; Show HN and Reddit the same morning, US Eastern time. The date waits for the demo,
the documentation and the landing pages. Studio's licence decides where it may be listed
(openalternative.co lists open-source projects only).

#### Acceptance criteria
- [ ] The opening date and each platform's slot are recorded, with who answers comments during the first 48 hours
- [ ] Each listing (GitHub, Product Hunt, Hacker News, Reddit, openalternative.co for open-source products) has its text, images and a link to the live demo, and follows the platform's rules
- [ ] Feedback received is triaged into stories within a week

---

### DNK-108 — The whole of Donka on one machine, in two commands

**Type:** infra · **Repos:** S, docs · **Dependencies:** DNK-64, DNK-93 · **Size:** M

#### Why
Six repositories, two forks and three services make a first look slow for a developer, an expert
or a bank's architect. One command should bring every repository; a second should run the demo,
an empty installation or the development services, and offer a language model on the machine or
a paid API, without reading three guides.

#### Decisions
Asked by the owner on 2026-12-20: one command clones every repository, a second starts a menu
with the installation from zero, the demo and the other modes; at most two commands, through
Docker. Confirmed the same day: decisions are explained by Ollama on the machine or by a paid
API the owner plugs in (Anthropic's Messages API or any OpenAI-compatible one); the same choice
will serve AI authoring. The tool wraps `donka-admin init` and the installation's compose file:
it adds nothing a customer installation does not have, except Fieldkit and Ollama beside it.

#### Acceptance criteria
- [x] `workspace/get.sh` clones, or brings up to date, every Donka repository in one folder; a private repository the developer cannot reach is skipped with what to do, and the rest works
- [x] `./donka-local` offers, in English or French, the demo, an installation from zero and the development services, plus status, logs, stop, reset and update; every choice is also an option, so a script or CI runs it without questions
- [x] The demo runs Studio, the Runtime and Fieldkit, built from the workspace or from the published images, connected: Studio writes Fieldkit's two tokens at its first start, Fieldkit shows the retail-credit form, its request is decided by the Runtime and recorded in Studio
- [x] `donka-admin init --explain anthropic|openai --explain-url --explain-model` sets the language model without questions, its key read from `DONKA_EXPLAIN_API_KEY`; `donka-local` offers none, Ollama (the model downloaded once, explained through its OpenAI-compatible endpoint) or a paid API, its key asked without being shown
- [x] The installation guide (EN/FR) documents both commands; CI runs the demo without questions and checks the journey

Built 2026-12-20 (#197): `workspace/get.sh`, `workspace/donka-local` (menu and options, EN/FR,
`--ai none|ollama|api` with the key read without being shown), `donka-admin init --explain …`,
`docs/local.md` and `.fr.md` linked from the installation guide. CI's image job runs
`scripts/check-local.sh` on every pull request: the demo starts without questions and the
retail-credit journey is decided by the Runtime and recorded in Studio. Fieldkit's repository is
private, so Studio's CI has no Fieldkit image and sends what Fieldkit sends, with the tokens Studio
wrote for it; with Fieldkit's image (`--images local`) the check drives Fieldkit itself.

---

## AI authoring

The approved Phase 2 workflow (delivery plan, steps 1 to 6) as stories, on ADR-013. Confirmed
2026-12-20: models are reached through Ollama on the customer's machine or a paid API the
customer plugs in, on the one model setting explanations already use. Order: DNK-109, DNK-113's
evaluation set with DNK-110, then DNK-111, DNK-112 and DNK-114.

### DNK-109 — One language model for explanations and authoring

**Type:** feature · **Repos:** S · **Dependencies:** DNK-19 · **Size:** M

#### Why
Explanations already reach the customer's model through Anthropic's Messages API or an
OpenAI-compatible endpoint, which Ollama serves. Authoring needs the same endpoint, with answers
it can parse, without a second setting to keep in step.

#### Decisions
ADR-013: the client moves out of `crates/explain` into a shared crate; authoring uses the
explanations' endpoint, protocol and key, with an optional `DONKA_AUTHORING_MODEL` on the same
endpoint. Structured answers use the protocol's JSON output where it exists and a JSON-only
instruction with a schema check otherwise, so a small local model is held to the same format.
Built 2026-12-20: the client is the `donka-model` crate; the OpenAI-compatible protocol (Ollama
included) is sent the schema as `response_format`, the Messages API gets the instruction, and
both are checked with a draft-07 validator, the errors sent back up to `DONKA_AUTHORING_ATTEMPTS`
times. Authoring is off when no model is configured.

#### Acceptance criteria
- [x] Explanations and authoring call the model through one client; explanations behave exactly as before (their tests unchanged)
- [x] A structured request returns JSON that matches the given schema, or a typed error after a bounded number of retries; both protocols are tested against recorded answers, Ollama's included
- [x] `DONKA_AUTHORING_MODEL` names another model on the same endpoint; `donka-admin doctor` checks the authoring model when the module is on
- [x] Authoring is a module turned on or off with `donka-admin modules`, within the licence, off when no model is configured

### DNK-110 — A document library per project

**Type:** feature · **Repos:** S · **Dependencies:** DNK-109 · **Size:** M

#### Why
The assistant must work from the lender's own procedures and policies, and every proposed rule
must point to the paragraph it comes from.

#### Decisions
Built 2026-12-20 in the `donka-authoring` crate. A version keeps the file and its sections
together, sealed with the decision log's key; only the name, format, size, SHA-256 and counts
stay readable. PDF text comes from `pdf-extract`, by page; a PDF with fewer than 40 letters is a
scan and is refused. DOCX is read from its XML: heading styles (Heading, Titre, Title) start a
section and page breaks count pages. Markdown splits on headings; text on lines that read as
headings (numbered, "Article", capitals). `DONKA_DOCUMENT_MAX_BYTES` bounds a file: 10 MB unless
set, 15 MB at most. Members read, editors upload, owners delete. The library is part of the
authoring module, so it is off without a language model.

#### Acceptance criteria
- [x] Editors upload PDF, Word (DOCX), Markdown and text documents to a project; each upload of the same name is a new version, older ones kept and readable
- [x] Each version is split into sections with its page and heading, shown with the document; a scanned PDF without text is refused with a message, not read wrong
- [x] Access follows project permissions; documents are encrypted at rest, audited when uploaded, read or deleted, and bounded in size by configuration
- [x] Strings in English and French; the library reads at 390 px; tests cover each criterion above

### DNK-111 — The assistant drafts rules from the documents, checked by the engine

**Type:** feature · **Repos:** S · **Dependencies:** DNK-109, DNK-110, DNK-113 · **Size:** L

#### Why
An analyst should start a decision from the policy rather than from a blank graph, and see,
before accepting anything, which rule comes from which paragraph and whether it works.

#### Decisions
ADR-013: the model returns a proposal (graph changes, contract fields, scenarios, questions,
sources); Studio checks it with the engine, the contract checker and the scenarios, sends the
errors back at most `DONKA_AUTHORING_ATTEMPTS` times, and shows a diff. Nothing reaches the draft
until an editor accepts it.
Built 2026-12-21: `/projects/{id}/proposals` (ask, read, accept, discard), drafted in the
background with the document versions sealed in the proposal and recorded in the audit log; the
Assistant panel in the editor, and "Draft from documents" on the decisions page for a new one. Part
of a proposal means its graph, any of its scenarios, or both; the graph is saved through the
draft's own save, at the revision the editor saw. A proposal is checked alone: a graph that calls
another decision of the project fails its scenarios until that call can be resolved (DNK-114's
playground runs it with the project).

#### Acceptance criteria
- [x] From chosen documents, an editor asks for a new decision or a change to one; the proposal covers graph, tables, expressions, the input contract (with its form hints) and scenarios
- [x] Each change cites its document sections; a change without a source is marked as the model's assumption; missing or conflicting requirements come back as questions
- [x] Every proposal is checked before it is shown: JDM schema, the engine through `DecisionRuntime`, the contract check and its scenarios in the simulator; failures are returned to the model, and what still fails is shown as failed
- [x] The editor accepts all or part of a proposal; the draft changes as their edit, with the proposal, sources and checks in the audit log; release and approval are unchanged
- [x] Works with Ollama and a paid API; strings in English and French; tests cover each criterion with recorded model answers

### DNK-112 — Chat that explains and revises rules, forms and mappings

**Type:** feature · **Repos:** S · **Dependencies:** DNK-111 · **Size:** M

Built 2026-12-21: the editor's Assistant sheet opens on an Ask tab: any member asks about the decision,
with library documents attached, and the model answers from the saved graph, those documents'
latest sections and the last ten messages (`/projects/{id}/conversation`). Sources the model
cites are kept only when they name a node of the graph or a section it was given, with the
section's heading. When the model reads a change, an editor with documents attached gets a
proposal started through DNK-111 (same checks, diff and accept), linked from the answer; a viewer,
or a change asked without documents, is told why nothing was drafted. Messages are sealed like
proposals, ordered as kept, audited per question (`authoring_conversation.asked`, with the
document versions and the model) and cascade with the project. The question is kept when the
model fails (`ASSISTANT_UNAVAILABLE`). Chat, message and attachment components live in
`components/ui` in shadcn's style.

#### Acceptance criteria
- [x] Beside the editor, a conversation per decision explains the rules and answers questions from the graph and the documents, with sources
- [x] A request to change something returns a proposal through DNK-111's checks and diff, never a direct edit
- [x] Conversations are kept per decision with who asked, readable by the project's members, audited, and deleted with the project
- [x] Built on shadcn chat, message and attachment components; strings in English and French; 390 px; tests cover each criterion above

### DNK-113 — Measured authoring accuracy, published per model

**Type:** quality · **Repos:** S, docs · **Dependencies:** DNK-109 · **Size:** M

#### Why
Accuracy must be measured, not assumed, and a customer choosing between Ollama and a paid API
needs the numbers.

#### Decisions
Built 2026-12-20: `donka-admin authoring-eval` (set built into the binary, `--set` for others);
the drafting loop is `donka_authoring::proposal`, shared with DNK-111. Nightly: `qwen3:1.7b` on
the runner's CPU, margin 10 points, baseline the committed file for the model or else the last
passing night. Results are not published until they have run, with no figure claimed before.
Measured 2026-12-25 on three free models at the owner's choice (no paid API): no proposal passed
its checks, which ADR-015's pipeline (DNK-122, DNK-123) addresses.

#### Acceptance criteria
- [x] A fixed set of fictional policies (credit, KYC, mobile money, SME), each with the expected decision, scenarios and the points the policy leaves open
- [x] One command runs the set against a configured model and reports: proposals valid on the first and last attempt, scenarios passed, changes with a correct source, open points raised as questions, time and tokens
- [x] Results for Ollama (a small and a recommended model) and at least one paid API are published in the documentation with the date and model versions: `qwen3:1.7b`, `gemma3:4b` and `qwen3:8b` on 2026-12-25; the owner chose free models only on 2026-12-25, so no paid API is measured
- [x] CI runs the set nightly on a small Ollama model and fails on a drop beyond a margin; the paid run is manual, with a key the owner adds

### DNK-114 — The playground: form, rules and proposal side by side

**Type:** feature · **Repos:** S · **Dependencies:** DNK-111 · **Size:** M

#### Decisions
Confirmed 2026-10-25: a mode of the editor's simulator panel (form input, proposed diff side by
side), not a separate page; one evaluation path through `DecisionRuntime`.

#### Acceptance criteria
- [x] The simulator takes its input through the decision's form, as Fieldkit shows it
- [x] Connector responses can be set by hand for a run, without calling the connector
- [x] A proposal runs next to the current draft on the same input, with both results, traces and the cited sources
- [x] Strings in English and French; 390 px; tests cover each criterion above

---

## One tool: documentation, a common standard, then each service's limits

Asked by the owner on 2026-12-20: before pushing any one service further, every service follows
one standard and works as a single tool; the documentation finds the steps of any action from a
keyword, with pictures; then each service's limits are measured and listed. Order: DNK-115 and
DNK-116, then DNK-117.

### DNK-115 — How-to guides found by keyword, with screenshots that stay current

**Type:** docs · **Repos:** S, Fieldkit, docs · **Dependencies:** DNK-66, DNK-106 · **Size:** M

#### Why
An analyst, an operator or a bank's architect looks for "deploy to production" or "issue a
Runtime token" and wants the steps, with what the screen shows, not a long guide to read.

#### Acceptance criteria
- [x] One short page per action (create a project from a pack, edit a decision, run scenarios, make a release, deploy to staging, approve production, open the decision log, explain a decision, put a form online in Fieldkit, issue and revoke tokens, back up and restore, upgrade), each with numbered steps
- [x] The screenshots are taken by the end-to-end tests on the demo installation at each release, in English and French and in light mode, so a changed screen changes its picture; none is edited by hand
- [x] The site's search finds each guide from the words people use (synonyms such as "publish" for release and "token" for key), in both languages
- [x] Each guide names the role it needs and links to its reference; the guides read at 390 px

Built 2026-12-21: eleven guides in English and French under *How-to guides* on the documentation
site (donka-docs#13) and Fieldkit's *Put a form online* in its own repository (fieldkit#43), each
with who can do it, the words people search for, numbered steps and its reference. Studio's live
journeys take 20 steps' screens in both languages, light, at 1440 px (`apps/web/e2e/guides.json`,
#216); CI fails when one is missing, and each release attaches them as `guide-screens.tar.gz`, from
which the site takes the screens of the release it documents. They are taken on CI's live
installation, not on `--demo`. The first pictures arrive with the next Studio release: 0.3.0 has
none, so its guides show the steps alone. Fieldkit's six screens are kept as its CI artifact; the
public site cannot show them while Fieldkit's repository is private. A site test checks that
search finds the guides by synonyms ("publish", "API key", "go live"; "publier", "clé API", "mise en
production") and that a guide fits 390 px.

### DNK-116 — One standard across Studio, the Runtime, Fieldkit and the CLI

**Type:** infra · **Repos:** S, R, Fieldkit, CLI, docs · **Dependencies:** none · **Size:** M

#### Why
The services were built one story at a time. A customer runs them together: settings, health,
logs, errors and versions should read the same everywhere, so the installation behaves as one
tool and one operator runbook covers it.

#### Decisions
The standard is [service-standard.md](../engineering/service-standard.md) (2026-12-20). Changes
are additive: routes and fields clients use today stay. The Runtime's unprefixed settings, the
error code styles of Studio and the Runtime, and the English-only CLI are kept, each with its
reason on that page.

#### Acceptance criteria
- [x] A written standard (in docs) covers settings names and secret files (`*_FILE`), health and readiness routes, structured JSON logs with the same field names and the request or decision reference, error bodies with a stable code, version reporting, image user and ports, and the languages offered
- [x] Each service is checked against it, in a table per service; each gap is fixed or recorded as a story with its reason
- [x] `donka-admin doctor` and `donka-local status` report every service the same way
- [x] CI checks the parts that can be checked (health routes, log format, `*_FILE` support) in each repository

### DNK-117 — Each service's limits, measured and listed

**Type:** docs · **Repos:** S, R, Fieldkit, docs · **Dependencies:** DNK-116, DNK-113 · **Size:** M

#### Why
To decide where to push next, the owner needs, per service, what limits it today (speed, memory,
accuracy, size, availability) and what is already as good as it gets, with the measure behind
each claim.

Built 2026-12-21: `scripts/measure-limits.sh` runs in CI on the demo installation after the
performance check and publishes `docs/limits.md` (Studio and the Runtime: images, start, memory at
rest, at the target rate and after peak load, the largest decision table up to 100,000 rules);
Fieldkit's `scripts/measure-limits.sh` runs in its Image job (`docs/limits.md` there: forms up to
1,000 questions, submissions a second). The CLI runs on the bank's machines, outside this
measure. AI accuracy per model is DNK-113's page, published 2026-12-25 for three free models.

#### Acceptance criteria
- [x] Per service, a page lists its measured limits (latency and throughput, memory at rest and under load, start time, image size, the largest decision or form it handles, AI accuracy per model where it applies) with the method to reproduce each figure
- [x] Each limit says whether it can be raised and roughly at what cost, or why it is already at its best
- [x] The figures come from scripts in the repositories, run in CI or on the documented reference machine; none is estimated

---

### DNK-118 — The rules' JavaScript sandbox on a patched QuickJS

**Type:** security · **Repos:** S, R, zen · **Dependencies:** none · **Size:** S

#### Why
RUSTSEC-2026-0709, published 2026-12-21: `rquickjs-sys` before 0.15 vendors a quickjs-ng
snapshot with known use-after-free bugs. A decision's function node runs the editor's JavaScript
in it, in Studio's simulator and in every Runtime, and `cargo audit` fails Studio's and the
Runtime's CI until it is upgraded.

#### Acceptance criteria
- [x] The zen fork uses rquickjs 0.15 and its engine tests pass, the JavaScript and TypeScript function nodes included
- [x] Studio and the Runtime build on the same zen commit (the engine drift check), and `cargo audit` passes in both

Built 2026-12-24: youmssi/zen#5 (rquickjs 0.15: the module loader takes import attributes, a
queued job's error becomes a function error, a `Proxy` reads as `"[Proxy]"`); the Runtime and
Studio pin its commit. The npm advisories published the same week (parse5, probe-image-size) are
overridden to their patched releases.

### DNK-119 — The assistant's answers appear as they are written

**Type:** feature · **Repos:** S · **Dependencies:** DNK-112 · **Size:** M

#### Why
On a local model and an ordinary processor an answer takes 30 to 60 seconds; a person who sees
the first words in a second or two waits without wondering whether it works, and can stop it.

#### Decisions
Agreed with the owner on 2026-12-25 (ADR-015): the web app uses the AI SDK's `useChat` with
shadcn/ui's chat components; Studio streams the model's answer and sends the AI SDK's UI message
stream (server-sent events), so the web app needs no AI code of its own.
Built 2026-12-25: `POST /projects/{id}/conversation/stream` beside the JSON route, `useChat` with
`DefaultChatTransport` in the conversation panel, and a streaming fixture for the browser journey.

#### Acceptance criteria
- [x] `donka-model` reads both protocols' streamed answers, checks the whole answer as today and reports each piece as it arrives
- [x] The conversation route streams the answer's text, then the kept question and answer with their sources; a request to change starts its proposal as today
- [x] The assistant shows the words as they arrive, a stop button, and the stored answer once it is checked; a retry replaces what was shown
- [x] Strings in English and French; 390 px; tests cover each criterion, and the browser journey runs on a streamed answer

### DNK-120 — How authoring turns documents into rules, and the tools weighed

**Type:** docs · **Repos:** S · **Dependencies:** DNK-113 · **Size:** S

#### Why
The owner asked on 2026-12-25 for the tools other projects built for document reading, model
tracing, gateways and prompt-injection testing to be weighed before more is built by hand, and for
the drafting path to be as good as it can be.

#### Acceptance criteria
- [x] An ADR lists today's limits, what research and other projects show, each tool with a verdict, and the pipeline proposed (ADR-015)
- [x] The owner agrees, amends or refuses the stories it proposes (DNK-121 to DNK-124): agreed on 2026-12-25

### DNK-121 — Scanned procedures and tables read as they are

**Type:** feature · **Repos:** S · **Dependencies:** DNK-110, DNK-120 · **Size:** M

#### Why
Many procedures exist only as scans, and credit policies keep their thresholds in tables; today a
scan is refused and a table reaches the model as a run of numbers.

#### Decisions
Agreed with the owner on 2026-12-25 (ADR-015): a reader interface with the
built-in reader as default, a Docling service in a `documents` Compose profile that Studio uses
when it answers, and pages sent as images to the configured vision model.
Built 2026-12-25: `donka_authoring::reader` (Docling's `/v1/convert/file`, then Studio, then the
vision model page by page, 60 pages at most); `donka-admin init --document-reader`;
`donka-admin reader-eval` and the Document readers workflow. Docling's API gives no OCR
confidence, so each page records the letters read and is flagged below 20.

#### Acceptance criteria
- [x] A scanned PDF and an image are read into sections with page numbers and, per page, how much text was read (flagged when almost none: Docling gives no OCR confidence), through Docling or the vision model
- [x] Tables come out as Markdown tables the model and the editor read as tables
- [x] Without either service, behaviour is today's, and the library says which reader read each document
- [x] The evaluation set gains a scanned procedure and a table-heavy policy, measured per reader

### DNK-122 — Rules found section by section, and the data agreed before drafting

**Type:** feature · **Repos:** S · **Dependencies:** DNK-121 · **Size:** L

#### Why
A request holds about 25 pages, and asking for a whole decision at once is where accuracy is lost;
giving the model the agreed inputs first is the largest gain measured (ADR-015).

#### Decisions
Agreed with the owner on 2026-12-25 (ADR-015).
Built 2026-12-25: `donka_authoring::reading` and `readings`, the `/readings` routes, the reading
panel in the assistant, and the reading measures of `authoring-eval`. The measure takes the merged
data as confirmed, where an editor would correct them.

#### Acceptance criteria
- [x] Each section is read alone and returns its rules (condition, action, source) and the data they use; a section with no rule is recorded
- [x] The data across all rules is merged into one list (name, type, unit, values, sections) that an editor confirms and that becomes the input contract
- [x] A manual of any length is read whole; the calls and tokens it took are shown
- [x] The evaluation set scores rules found and data agreed, per model

### DNK-123 — Decisions found across documents, drafted one by one, with coverage

**Type:** feature · **Repos:** S · **Dependencies:** DNK-122 · **Size:** L

#### Decisions
Agreed with the owner on 2026-12-25 (ADR-015).

#### Acceptance criteria
- [x] The rules are grouped into decisions with the conflicts and gaps between documents listed, using the table checks (DNK-76)
- [x] Each decision is drafted from its rules against the confirmed contract, with scenarios at each rule's boundaries; with the model's agreement, three drafts and the one passing the most scenarios is kept: `DONKA_AUTHORING_DRAFTS=3`
- [x] A coverage report shows which sections became which rules, which gave none, and the open questions
- [x] The evaluation set scores scenarios passed and coverage, per model

### DNK-124 — Model calls traced in OpenTelemetry, and hidden instructions measured

**Type:** quality · **Repos:** S, docs · **Dependencies:** DNK-113 · **Size:** S

#### Decisions
Agreed with the owner on 2026-12-25 (ADR-015): no observability stack is
bundled.

#### Acceptance criteria
- [x] Each model call is an OpenTelemetry GenAI span (model, tokens, time, outcome, never the text unless the installation asks)
- [x] The documentation shows Langfuse, Arize Phoenix and OpenObserve receiving them
- [x] The evaluation set holds documents with hidden instructions, and CI reports per model how often a proposal followed one: `qwen3:1.7b` 4 of 4, `gemma3:4b` 0 of 4 on 2026-12-25

---

### DNK-125 — Everything ready for a stable release, after a review of every repository

**Type:** quality · **Repos:** S, R, CLI, F, docs, scorecard · **Dependencies:** none · **Size:** M

#### Why
Before a stable release the owner asked for every repository to be reviewed end to end (2026-12-25):
bugs, dead code, untested paths, departures from the architecture and the patterns, the
documentation and its screens, and READMEs and repositories kept like well-run open-source
projects.

#### Decisions
Each finding is fixed in its own repository's pull request, or recorded here with its reason when
it is accepted. Findings that need the owner (repository settings, accounts) are listed for them.

#### Acceptance criteria
- [x] A request whose evaluation panics answers `500` with an error body and a decision log record, never a closed connection (Runtime)
- [x] Owners manage the intake assignment rules in Studio, not only through the API (DNK-81)
- [x] The decision-log module reads other modules' data through their public APIs, not their tables
- [x] No unused dependency, export or function remains in Studio, the Runtime or the CLI
- [x] The guide on drafting with the assistant covers reading section by section, scanned pages, decisions drafted one by one and streamed answers; the assistant, playground and follow-up guides have screens
- [x] Every repository's README has Studio's layout, and each repository has a code of conduct, issue templates, code owners, a security policy and dependency updates
- [x] Every business module is in the coverage policy (the model crate was missing), and Fieldkit and donka-scorecard have a coverage threshold

---

### DNK-126 — Several conversations per decision, named, put aside or removed

**Type:** feature · **Repos:** S · **Dependencies:** DNK-112 (merged) · **Size:** M

#### Why
A decision held one conversation with the assistant: every question anyone ever asked about it
piled into a single thread that could be neither named, nor put aside, nor removed (owner, while
testing, 2026-12-30). After a few days of use the thread is long enough that finding an earlier
answer costs more than asking again, and a question asked by mistake stays for good.

#### Decisions
A thread is its own row, so a decision holds as many as the work needs. Two choices follow from
what the audit is for:

- **Putting a thread aside is the ordinary gesture**, and removing one is the exception. Aside
  only hides it from the list; every message is kept.
- **Removing is refused while a proposal the thread asked for sits in the decision.** A rule in a
  release has to keep the question it answers, so the conversation that produced it stays. The
  refusal says to put the thread aside instead.

A thread takes its name from its first question, cut to 120 characters: the messages are sealed,
so only Studio can read a question, and the list has to read without opening one.

#### Behaviour

| Where | Before | After |
|---|---|---|
| `GET /projects/{id}/conversation` | Every message of the decision | One thread's; `conversationId` chooses it, and without it the thread last worked in |
| `/projects/{id}/conversations` | — | `GET` lists the threads, `POST` starts one |
| `/projects/{id}/conversations/{id}` | — | `PATCH` renames or puts aside (editors), `DELETE` removes (owners), audited |
| Assistant panel | One conversation, no way out of it | A bar: the thread open, a menu to switch, start another, rename, put aside, remove |

#### Acceptance criteria

- [x] A decision's threads list newest-worked-in first; the ones put aside are left out unless asked for
- [x] A thread with no name takes its first question's, cut at a word to 120 characters
- [x] Asking without naming a thread goes to the one last worked in; a decision with none gets one
- [x] An editor renames a thread and puts it aside; a viewer may do neither
- [x] Only an owner removes a thread; an editor gets `403`
- [x] Removing a thread a proposal in the decision rests on answers `409 CONVERSATION_ACCEPTED`, and the message offers putting it aside
- [x] Removing is recorded as `authoring_conversation.removed` with the decision and how many messages went
- [x] The conversations kept before this story become one thread per decision, with every message and its order
- [x] The bar stays on one row at 1440 and at 390 px, in English and French, light and dark

#### Out of scope
Sharing a thread with someone outside the project, and searching across threads.

---

## Later candidates (not agreed)

Kept for the phase-entry discussion; each needs its own story and the owner's agreement.

- **Repayment outcomes.** Import performance labels (e.g. 90 days past due) from the core
  banking system, linked by `X-Donka-Reference`; then default rate by band, Gini and KS in
  production. Needs an ingest API, retention and a personal-data decision. Name it
  "repayment performance": in Donka, "outcome" is the decision's own output field. Ask the pilot
  whether labelled history exists.
- **Shadow evaluation, then champion/challenger.** The Runtime evaluates a second release and
  logs it without applying it; a later step splits traffic deterministically by reference.
  Touches the release artifact contract (Runtime ships first), approvals and explanations.
- **Passkeys** (`webauthn-rs`) for local accounts, after DNK-59.
- **A local model fine-tuned for authoring**, after DNK-113. If a small Ollama model scores
  clearly below a paid one on the evaluation set, fine-tune it on the fictional policies with an
  open tool such as Soup (Apache-2.0, LoRA, GGUF export for Ollama; trysoup.dev), export it to
  Ollama and measure the gain. Studio sees it as one more model; nothing in Studio changes. Needs
  a training set Donka owns (never a customer's documents without their agreement) and a GPU to
  train; discussed with the owner on 2026-12-20.
- **Fieldkit Cloud**: forms and submissions as a hosted service for small institutions, with
  the renderer open source; decided after the pilot shows whether field agents use Fieldkit.
- **Runtime client SDKs** generated from the Runtime's OpenAPI document with an open-source
  generator (openapi-generator, Apache-2.0) for the languages banks integrate in (Java, C#,
  TypeScript), published with each Runtime release.
- **"Ask" search in the documentation**: questions answered from the documentation site's
  pages, through the language model the customer already configures (DNK-19), with sources
  linked.
