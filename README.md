![Donka Studio](.github/assets/banner.svg)

<h1 align="center">Donka Studio</h1>

<p align="center">
    The business rules management system: build, test, approve and release decisions, then explain every one of them
</p>

<p align="center">
    <a href="https://github.com/youmssi/donka/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/youmssi/donka/ci.yml?branch=develop&label=CI" alt="CI"/></a>
    <a href="https://github.com/youmssi/donka/releases/latest"><img src="https://img.shields.io/github/v/release/youmssi/donka?label=release" alt="Latest release"/></a>
    <a href="https://scorecard.dev/viewer/?uri=github.com/youmssi/donka"><img src="https://api.securityscorecards.dev/projects/github.com/youmssi/donka/badge" alt="OpenSSF Scorecard"/></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-proprietary-555" alt="License: proprietary"/></a>
    <img src="https://img.shields.io/badge/rust-stable-b7410e?logo=rust&logoColor=white" alt="Rust stable"/>
    <img src="https://img.shields.io/badge/Next.js-static%20export-000?logo=nextdotjs&logoColor=white" alt="Next.js static export"/>
    <img src="https://img.shields.io/badge/PostgreSQL-18-4169e1?logo=postgresql&logoColor=white" alt="PostgreSQL 18"/>
    <img src="https://img.shields.io/badge/zen--engine-2.1.6-1d4f91" alt="zen-engine 2.1.6"/>
    <img src="https://img.shields.io/badge/i18n-English%20%C2%B7%20Fran%C3%A7ais-1d4f91" alt="English and French"/>
</p>

<p align="center">
    <a href="https://github.com/youmssi/donka-docs">Documentation</a> ·
    <a href="docs/ARCHITECTURE.md">Architecture</a> ·
    <a href="docs/ROADMAP.md">Roadmap</a> ·
    <a href="docs/backlog/stage-1.md">Backlog</a> ·
    <a href="docs/adr/README.md">Decisions</a> ·
    <a href="CONTRIBUTING.md">Contributing</a> ·
    <a href="SECURITY.md">Security</a>
</p>

## Introduction

Donka is a business rules management system (BRMS), and Donka Studio is where the rules live.
Teams model their rules visually as decision graphs, tables and expressions, test them on
scenarios, version and compare them, have each production release approved by a second person,
and deploy it. Every decision served afterwards can be found, explained in plain language and
replayed against the release that made it.

A rule takes JSON in and gives JSON out, so Studio belongs to no single trade: eligibility,
pricing, limits, routing or compliance checks follow the same workflow. Banking risk and credit
is where Donka is applied first, when Studio works with the
[Donka Runtime](https://github.com/youmssi/donka-runtime),
[donka-scorecard](https://github.com/youmssi/donka-scorecard),
[Fieldkit](https://github.com/youmssi/fieldkit) and the [starter packs](packs/README.md).

Studio is self-hosted, one installation per organisation: a web app and the service behind it,
built on the open-source [ZEN engine](https://github.com/gorules/zen) (MIT).

## Features

- **Visual authoring**: decision graphs, decision tables and expressions in the JDM editor, with
  autosave and conflict detection
- **Simulation and test scenarios**: run a decision on sample input, save it as a scenario, and
  see every scenario's result each time a version is saved
- **Versions and diff**: save versions, compare any two side by side, restore an older one
- **Releases and environments**: frozen, semantically versioned releases deployed to `staging`
  and `production`, with per-environment Runtime tokens
- **Four-eyes approvals**: production needs a second person, who reviews the diff and the test
  results; nobody approves their own release
- **Rollback**: put a previous release back live in one step, audited
- **Connectors**: call an external API, such as a credit bureau, KYC or AML provider, with mocks in Studio
  and secrets kept on the Runtime
- **Decision log and replay**: every production decision, encrypted at rest, searchable by
  reference, outcome or date, and replayable against its release
- **Plain-language explanations**: an answer in English or French from your own LLM endpoint,
  with sensitive fields kept out
- **Audit log**: every change, by whom and when, filterable and exportable to CSV
- **CI/CD**: pipelines pull release artifacts with read-only CI tokens and the
  [Donka CLI](https://github.com/youmssi/donka-cli)
- **Drafting from documents**: a document library per project, scanned pages included; the
  assistant reads a policy section by section, agrees the data with you, groups the rules into
  decisions and drafts each one, checked by the engine before you accept any of it (Ollama or a
  paid API, [measured per model](docs/authoring-accuracy.md))
- **Playground**: a form, the rules and a proposal side by side, with the applicants a change
  swaps in or out
- **Packs**: start a project from a ready-made decision (retail credit, KYC risk rating,
  mobile-money limits, SME treasury) or from a scorecard built with
  [donka-scorecard](https://github.com/youmssi/donka-scorecard)
- **Effective dates and impact**: schedule a policy for a date, see which past applicants a
  change affects, and watch the decision mix and population stability after release
- **Requests and follow-up**: pre-qualification from a [Fieldkit](https://github.com/youmssi/fieldkit)
  form, assigned to branch staff, verified, with every call logged
- **People's rights**: find, report on and anonymise one person's decisions, and review a
  contested decision
- **Sign-in**: the organisation's identity provider (OIDC) or a password with a second step

## How Studio fits

Studio is the control plane. It never answers your systems' requests itself: it publishes
signed releases, which the Runtime serves, and it receives what the Runtime decided.

```mermaid
flowchart LR
    subgraph studio["Donka Studio · this repository"]
        web["Web app<br/>Next.js"] --> api["API and jobs<br/>Rust · Axum"]
        api --> db[("PostgreSQL")]
    end
    scorecard["donka-scorecard"] -- "pack" --> studio
    studio -- "signed releases" --> store[("Release storage<br/>S3 · MinIO · folder")]
    store -- "hot reload" --> runtime["Donka Runtime"]
    runtime -- "decision log" --> studio
    systems["Your systems"] -- "evaluate" --> runtime
    cli["Donka CLI"] -- "pulls releases<br/>and contracts" --> studio
    fieldkit["Fieldkit<br/>(optional)"] -- "contract,<br/>follow-up requests" --> studio
    fieldkit -- "evaluate" --> runtime
    style studio fill:#e8eef7,stroke:#1d4f91,stroke-width:2px
```

| Repository | What it is |
| --- | --- |
| **youmssi/donka** (this repo) | Studio: authoring, tests, releases, approvals, audit, decision log, explanations |
| [youmssi/donka-runtime](https://github.com/youmssi/donka-runtime) | The decision service your systems call; serves published releases (fork of `gorules/agent-public`, MIT) |
| [youmssi/donka-cli](https://github.com/youmssi/donka-cli) | Pulls releases and input contracts into CI/CD pipelines (fork of `gorules/cli`, MIT) |
| [youmssi/fieldkit](https://github.com/youmssi/fieldkit) | A standalone form tool that can also put a Studio release's questions online |
| [youmssi/donka-scorecard](https://github.com/youmssi/donka-scorecard) | Builds a statistical scorecard and exports it as a pack Studio imports |
| [youmssi/donka-docs](https://github.com/youmssi/donka-docs) | The product documentation, built for each release |

## Stack

| Part | Technology |
| --- | --- |
| API and background jobs | Rust (stable), Axum 0.8, Tokio, SQLx 0.9 |
| Rules engine | [ZEN engine](https://github.com/gorules/zen) 2.1.6, the same version as the Runtime |
| Database | PostgreSQL 18, decision records encrypted at rest |
| Web app | Next.js 16 (static export, served by the API on one origin), React 19, TanStack Form and Query, Tailwind CSS 4, shadcn/ui on Radix, next-intl (English, French) |
| Rule editor | JDM editor, a maintained fork |
| Drafting assistant | AI SDK 7, with Ollama on the server or a paid API |
| Release storage | S3 or an S3-compatible store (MinIO, Ceph), or a folder on one server |
| Sign-in | OpenID Connect, or a password with a second step |
| Observability | tracing, OpenTelemetry over OTLP |
| Tests | cargo test, Vitest, Playwright on the running stack, Storybook |

## Install

**Everything on your machine, in two commands** (Studio, the Runtime and Fieldkit, connected,
with a language model on the machine or a paid API): [Donka on your machine](docs/local.md)
([français](docs/local.fr.md)).

Studio's repository is private: sign in once with the [GitHub CLI](https://cli.github.com)
(`gh auth login`), with an account that can read it.

```bash
gh api -H 'Accept: application/vnd.github.raw' 'repos/youmssi/donka/contents/workspace/get.sh?ref=develop' | bash
cd donka-workspace && ./donka-local
```

Studio, a Runtime, PostgreSQL and MinIO on one server, with defaults that work out of the box:

```bash
docker compose --profile full up -d                 # Studio on :8080, Runtime (staging) on :8090
docker compose logs app | grep setup-password       # the first administrator's one-time link
```

Then set your own secrets and run the post-deploy smoke test: the
[install and operations guide](docs/install.md) ([français](docs/install.fr.md)) covers it,
with backups, upgrades and the rotation of secrets.

## Quick start (development)

Requirements: Rust stable, Node 22 with pnpm, Docker (Postgres, MinIO and Mailpit).

```bash
docker compose up -d postgres minio minio-init mailpit
export DATABASE_URL=postgres://donka:donka@localhost:5432/donka

DONKA_BOOTSTRAP_ADMIN_EMAIL=you@bank.example DONKA_PUBLIC_URL=http://localhost:3000 \
DONKA_COOKIE_SECURE=false cargo run -p donka-app      # API on :8080 under /api/v1

pnpm --dir apps/web install && pnpm --dir apps/web dev  # web app on http://localhost:3000
```

On first start the app prints a one-time link to choose your password. Invitation and reset
emails land in Mailpit (http://localhost:8025). Every setting is listed in
[.env.example](.env.example).

<details>
<summary>More: production build, health endpoints, calling the API</summary>

- **The container image**: `docker build -f apps/app/Dockerfile --build-arg SERVICE_VERSION=1.0.0 -t donka-studio .`,
  then `scripts/check-image.sh donka-studio 1.0.0` (non-root, healthy, reports its version)
- **One origin, as in production**: `pnpm --dir apps/web build && DONKA_WEB_DIR=apps/web/out cargo run -p donka-app`
- **Health** `/api/v1/health` · **Readiness** `/api/v1/ready` · **OpenAPI** `/api/v1/openapi.json`
- **The API directly**: every request that changes data sends the `x-donka-csrf: 1` header.

```bash
curl -s -c jar -X POST localhost:8080/api/v1/auth/sign-in -H 'x-donka-csrf: 1' \
  -H 'content-type: application/json' -d '{"email":"you@bank.example","password":"..."}'
curl -s -b jar -X POST localhost:8080/api/v1/simulate -H 'x-donka-csrf: 1' \
  -H 'content-type: application/json' \
  -d '{ "decisions": { "table": <a JDM graph> }, "key": "table", "context": { "input": 12 } }'
```

</details>

## Documentation

The product documentation, for the teams that evaluate, integrate and run Donka (get started,
integrate, operate, security answers, generated API and CLI references, in English and French),
is built for each release from these pages in [donka-docs](https://github.com/youmssi/donka-docs).

| Page | What it covers |
| --- | --- |
| [Install and operate](docs/install.md) · [Installer et exploiter](docs/install.fr.md) | Docker Compose install, smoke test, backups, upgrades, secrets |
| [Starter packs](packs/README.md) | Ready-made projects for the CEMAC (credit, KYC, mobile money) to import and adapt; duplicate and export projects as packs |
| [Architecture](docs/ARCHITECTURE.md) | Modules, data flow, security baseline |
| [Artifact format](docs/artifact-format.md) | What Studio publishes for the Runtime (`.config/project.json`) |
| [Decision-log feed](docs/decision-log-feed.md) | How Runtimes send decisions to Studio |
| [Live demo runbook](docs/live-demo.md) | Setting up and operating the public demo on free plans, stage by stage |
| [Performance](docs/performance.md) · [Performance (FR)](docs/performance.fr.md) | Load-test targets, results and how to reproduce them |
| [Limits](docs/limits.md) · [Limites (FR)](docs/limits.fr.md) | Image size, start, memory and the largest decision, measured, and what can be raised |
| [Authoring accuracy](docs/authoring-accuracy.md) · [Précision de l'aide à l'écriture (FR)](docs/authoring-accuracy.fr.md) | How well a model drafts rules from a policy, how it is measured, and the results |
| [Threat model](docs/security/threat-model.md) · [Security policy](SECURITY.md) | Threats, mitigations and open items; how to report a vulnerability |
| [Rules sync](docs/rules-sync.md) | How CI pipelines pull release artifacts |
| [Engineering guides](docs/engineering/) | Principles, backend and frontend conventions |
| [Delivery plan](docs/delivery-plan.md) | Approved phase scope, feature testing and readiness gates |
| [Foundation evidence](docs/engineering/foundation-evidence.md) | Acceptance audit and remaining readiness gaps |
| [Live feature tests](docs/engineering/live-tests.md) | Playwright against the running stack and feature coverage |
| [Component previews](docs/engineering/storybook.md) | Storybook, shared UI states and browser checks |
| [Decisions (ADRs)](docs/adr/README.md) · [Roadmap](docs/ROADMAP.md) · [Backlog](docs/backlog/stage-1.md) | Why, what next, and the stories |

## Contributing

Read [AGENTS.md](AGENTS.md) and [CONTRIBUTING.md](CONTRIBUTING.md) first. Each story gets a
`dnk-<n>-<slug>` branch, squash-merged into `develop`; the repository map is in
[AGENTS.md](AGENTS.md#8-repository-map).

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked                      # integration tests need DATABASE_URL
pnpm --dir apps/web lint && pnpm --dir apps/web typecheck && pnpm --dir apps/web test
node scripts/check-links.mjs                         # every relative link and heading of the docs
```

## License

Donka Studio is proprietary, see [LICENSE](LICENSE). Open-source components keep their own
licenses, see [NOTICE](NOTICE).
