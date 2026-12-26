# Roadmap

Stage 1 is the MVP for one self-hosted pilot (a bank or microfinance lender). Stories and
acceptance criteria: [`docs/backlog/stage-1.md`](backlog/stage-1.md). One story at a time, each
merged before the next.

Phase scope, owner decisions and exit gates: [Delivery plan](delivery-plan.md). Every rules-platform
and credit-scoring capability, and where it stands: [Capability map](capability-map.md).
Phase 1 is Studio + Runtime + CLI with a second sign-in step and a signed immutable candidate
release path (DNK-88); Fieldkit, AI authoring and SSO are Phase 2; global roles are Phase 3.

Already on `develop` before the playbook was adopted: Cargo workspace, `crates/engine`
(`DecisionRuntime` + `ZenRuntime` on zen-engine 2.0.1), `apps/app` with health and simulate, CI,
docker-compose for PostgreSQL, MinIO and Mailpit.

## Stage 1 order

| # | Story | Repos |
|---|---|---|
| 1 | DNK-1 Work the same way in every Donka repo | S R C |
| 2 | DNK-2 API conventions | S |
| 3 | DNK-3 Persistent storage | S |
| 3b | DNK-25 Practices from the upstream codebases (docs) | S |
| 4 | DNK-12 Runtime on engine 2.0.1, own name | R |
| 4b | DNK-31 Local stack images and CI engine-drift check | S |
| 5 | DNK-4 Sign in | S |
| 6 | DNK-5 Invitations and password reset | S |
| 7 | DNK-6 Web foundation | S |
| 8 | DNK-7 Projects and members | S |
| 8b | DNK-33 People: invite and manage accounts | S |
| 9 | DNK-11 Audit log | S |
| 9b | DNK-34 Sidebar shell and one component system | S |
| 10 | DNK-8 Edit and simulate | S |
| 11 | DNK-9 Versions and diff | S |
| 12 | DNK-10 Test scenarios | S |
| 13 | DNK-13 Hashed per-environment tokens | R S |
| 14 | DNK-14 Releases and environments | S |
| 15 | DNK-15 Approval gate | S |
| 16 | DNK-16 Rollback | S |
| 17 | DNK-17 Connectors | R S |
| 18 | DNK-18 Decision log | R S |
| 19 | DNK-19 AI explain | S |
| 20 | DNK-20 rules-sync API | S |
| 21 | DNK-21 Donka CLI | C |
| 22 | DNK-22 Runtime rate limits | R |
| 23 | DNK-23 One-command install | S |
| 24 | DNK-24 Credit starter pack | S |
| 25 | DNK-37 One input contract for the rules and the form | S R |
| 26 | DNK-38 Forms pull and check the input contract | C |
| 26b | DNK-44 One form hook for Studio and Fieldkit | S |
| 27 | DNK-40 Rotate the decision-log key | S |
| 28 | DNK-43 Packs: import, duplicate, export | S |
| 29 | DNK-41 First-run onboarding | S |
| 30 | DNK-42 Wording that fits any industry | S |
| 31 | DNK-45 Show and hide passwords | S |
| 32 | DNK-46 Environment cards fit phones | S |
| 33 | DNK-29 Shared component previews and browser checks | S |
| 34 | DNK-47 Agreed delivery plan and foundation evidence | S |
| 35 | DNK-48 Live feature-test foundation; extend per feature group | S R C |
| 35b | DNK-51 Identity, projects and permission browser coverage | S |
| 35c | DNK-52 Editor, contracts, versions and scenarios | S R |
| 35d | DNK-53 Approval, rollback, Runtime and connectors | S R |
| 35e | DNK-54 Decision records, explanations and audit | S R |
| 35f | DNK-55 Packs, onboarding and CLI integration | S C |
| 36 | DNK-59 Two-step sign-in with an authenticator app | S |
| 37 | DNK-62 Bring the decision engine up to date | R S |
| 37b | DNK-76 Find gaps and overlaps in decision tables | S |
| 38 | DNK-68 Partition the decision log by month | S |
| 38b | DNK-75 Rights of the people decisions are about | S |
| 39 | DNK-63 Connectors that authenticate like the core banking system | R S |
| 40 | DNK-65 Read secrets from files | S R |
| 41 | DNK-64 A first decision five minutes after install | S R |
| 41b | DNK-77 Licence file for Studio | S |
| 41c | DNK-74 Guided setup with chosen modules | S R |
| 42 | DNK-67 Measured performance with published targets | R S |
| 43 | DNK-49 Enforce coverage, dependency and image security gates | S R C |
| 44a | DNK-83 Function nodes cannot reach the network | S R |
| 44a | DNK-84 Connector secrets go only where the installation allows | R S |
| 44a | DNK-85 Browser security headers | S |
| 44a | DNK-86 Studio and the Runtime listen on localhost by default | S |
| 44a | DNK-87 Signed release artifacts | S R |
| 44b | DNK-73 A trust dossier banks can verify | S R C |
| 45 | DNK-50 Isolated backup, restore and upgrade rehearsal, with RPO/RTO and Runtime availability | S R C |
| 46 | DNK-66 Product documentation for the organisations that run Donka | docs S R C |
| 47 | DNK-89 Repair the full release browser matrix | S |
| 48 | DNK-90 Isolate authentication rate-limit probes | S |
| 49 | DNK-91 Wait for the signed-out route to settle in WebKit | S |
| 50 | DNK-94 Sign out in one navigation | S |

Practices from the upstream codebases, scheduled next to the stories that need them:
DNK-26 `/version` (after DNK-4), DNK-28 container builds (before DNK-23), DNK-27 OpenTelemetry
(before DNK-23), DNK-30 generated changelogs (before the first release PR), DNK-32 rate limits
on sign-in and password reset (before the pilot).

## Stage 2: governance depth
Fieldkit Stage 1 (forms from DNK-37), document-assisted AI rule creation and chat editing,
connector/field mappings and the owner playground. Proposed edits require an owner-reviewed
diff before application to a draft; normal release approval remains. Branches, N-eyes approvals,
webhooks, GitSync and more connectors remain in this phase. Agreed candidates in
[`backlog/stage-2.md`](backlog/stage-2.md): DNK-60 single sign-on, DNK-56 swap-in/swap-out
on past decisions, DNK-57 decision mix and stability, DNK-58 the same in the playground, and
DNK-61 the open-source `donka-scorecard` package, with DNK-70 batch evaluation, DNK-71
protected characteristics and DNK-72 Fieldkit on its own with XLSForm. From the first bank
pilot's requirements: DNK-93 Fieldkit Web (ADR-009) with DNK-95 to DNK-103, Fieldkit on its own like Tally (ADR-010) with a portal on the organisation's domain (ADR-011), then DNK-80 pre-qualification on the lender's website without documents, DNK-81
the intake queue for branch staff and DNK-82 verified evaluation with declared-versus-verified
gaps. DNK-108 (owner request, 2026-12-20) runs everything on one machine in two commands. AI authoring is DNK-109 to DNK-114 on ADR-013 (Ollama or a paid API, confirmed 2026-12-20). DNK-115 to DNK-117 (owner request, 2026-12-20) add how-to guides found by keyword with screenshots, one standard across the services, then each service's measured limits. DNK-118 patches the rules' JavaScript sandbox. DNK-119 (owner agreement, 2026-12-25) streams the assistant's answers; DNK-120 weighs the tools for document reading, tracing, gateways and prompt-injection testing in ADR-015 and DNK-121 to DNK-124 build the staged drafting pipeline it sets out (agreed 2026-12-25). DNK-125 (owner request, 2026-12-25) fixes what a review of every repository found before a stable release. Define and agree the detailed
story order at phase entry; see the [approved scope](delivery-plan.md#phase-2--assisted-creation-fieldkit-and-governance).

## Stage 3: enterprise
Global roles, path coverage, policy-document editor, MCP bridge in Studio, ISO/IEC 27001 and SOC 2
program, Case Tracker, optional multi-tenant SaaS.
By owner decision on 2026-11-16, DNK-69's independent penetration test, vendor selection,
remediation/retest and approved sanitized attestation are also scheduled for Phase 3. Customer
policy values, the named pilot target and pilot acceptance/stop criteria are deferred to the end
of Phase 3. Complete the test and record those customer decisions before any pilot; production
deployment also requires explicit owner approval. Refresh the test scope after Phase 2
architecture is established.
