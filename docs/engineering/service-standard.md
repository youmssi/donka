# One standard across the services (DNK-116)

A customer runs Studio, the Runtime and Fieldkit together, and pipelines use the CLI. This page
is the contract they share: settings, health, logs, request references, errors, versions,
images and languages. An operator who knows one service knows them all, and one runbook covers
the installation.

Each rule says what every service does. The table under it says where each service stands on
2026-12-20, and what happens to each gap: **fixed** in the story named, or **kept**, with the
reason. A rule that cannot change without breaking installations or clients already in use is
kept, and the reason is written down. Additive changes come first: an old route or field stays
when a new one is added.

Services: **Studio** (`youmssi/donka`, `apps/app` and `donka-admin`), **Runtime**
(`youmssi/donka-runtime`), **Fieldkit** (`youmssi/fieldkit`, `fieldkit-server`), **CLI**
(`youmssi/donka-cli`).

## 1. Settings

- Settings are environment variables in capitals with underscores, under the service's prefix:
  `DONKA_` for Studio and the CLI, `FIELDKIT_` for Fieldkit.
- Every secret setting `X` can be given as a file instead, `X_FILE` (Docker and Kubernetes
  secrets, vault agents). Setting both is an error that names the two variables.
- A wrong value stops the service at start with a message that names the variable and says what
  it expects. A service never starts with a setting it could not read.
- Every setting is listed with its default in the service's `.env.example` or its settings page.

| | Prefix | `X_FILE` for secrets | Stops on a wrong value |
| --- | --- | --- | --- |
| Studio | `DONKA_` (`DATABASE_URL` too) | yes | yes |
| Runtime | none: `SECTION__KEY` (`DECISION_LOG__URL`) | yes | yes |
| Fieldkit | `FIELDKIT_` | yes | yes |
| CLI | `DONKA_` | **no** (`DONKA_TOKEN`) | yes |

- Runtime prefix: **kept.** Every Runtime installation, Helm value and guide uses these names,
  and the Runtime is also run on its own, without Studio. Renaming them, or adding a second name
  for each, would cost customers more than the prefix gains. The settings page lists them.
- CLI `DONKA_TOKEN_FILE`: **fixed** in DNK-116 (CLI).

## 2. Health, readiness and version

Every service that listens answers three routes, with no session or token:

| Route | Answers | Means |
| --- | --- | --- |
| `GET /health` | `200`, `ok` (text) | The process serves requests. Touches nothing else. |
| `GET /ready` | `200`, `ready` (text), or `503` with an error body (section 5) | What the service needs to do its work answers: the database for Studio and Fieldkit with accounts, the rules for the Runtime. |
| `GET /version` | `200`, `{"service": "donka-studio", "version": "1.4.0"}` | The running release; `unknown` for a local build. |

Orchestrators probe `/health` for liveness and `/ready` for readiness. A route the service
answered before stays, so no probe or monitor breaks.

| | `/health` | `/ready` | `/version` |
| --- | --- | --- | --- |
| Studio | **under `/api/v1`** only | **under `/api/v1`** only | **under `/api/v1`** only, without `service` |
| Runtime | **no**: `/api/health` answers `healthy` | **no** | **no**: `/api/version`, text |
| Fieldkit | **no**: `/api/health` answers `{"status":"ok"}` | **no** | **no** |

- Studio: **fixed** in DNK-116 (Studio): the three routes also answer at the root, and
  `/version` gains `service`; `/api/v1/health`, `/api/v1/ready` and `/api/v1/version` stay.
- Runtime: **fixed** in DNK-116 (Runtime): `/health`, `/ready` (rules loaded) and `/version`
  are added; `/api/health` and `/api/version` stay as they are.
- Fieldkit: **fixed** in DNK-116 (Fieldkit): `/health`, `/ready` (database when accounts are
  on) and `/version` are added; `/api/health` stays.

## 3. Logs

- One JSON object per line on standard output. Nothing is written to files.
- Every line has `timestamp` (RFC 3339, UTC), `level` (`DEBUG`, `INFO`, `WARN`, `ERROR`) and
  `message`. A line written while answering a request has `requestId` (section 4); a line about
  one decision has `decisionId`. The service is named by where the line comes from: Compose,
  Kubernetes and log shippers label each container's lines, so no field repeats it.
- Each request writes one line when it ends: method, route, status and duration in
  milliseconds.
- Logs never hold a secret, a token, a password, an answer to a form or a person's identifier.
  They hold references: request, decision, project.
- `<PREFIX>LOG_FORMAT=text` gives readable lines for a terminal; JSON is the default.
  `RUST_LOG` (Rust services) or `FIELDKIT_LOG_LEVEL` sets the level; `info` by default.

| | JSON by default | Request line | `requestId` in lines |
| --- | --- | --- | --- |
| Studio | **no**: readable text | yes (tower-http trace) | yes, in spans |
| Runtime | yes | **no** | **no** |
| Fieldkit | yes | **no** | **no** |

- Studio: **fixed** in DNK-116 (Studio): JSON by default, `DONKA_LOG_FORMAT=text` for the old
  output.
- Runtime request line and `requestId`: **fixed** with section 4, in DNK-116 (Runtime).
- Fieldkit: **fixed** in DNK-116 (Fieldkit): one line per request, with its reference.

## 4. Request references

- A request may carry `X-Request-Id`. A service keeps it when it is safe (letters, digits, `-`
  and `_`, 64 characters at most) and makes one otherwise.
- The service sends it back in the `X-Request-Id` response header, writes it in its log lines
  and in its error bodies, and passes it on when it calls another service for that request:
  Fieldkit to the Runtime and to Studio.
- The Runtime sends decision records to Studio in batches, after the answer, so no request is
  open then. The decision id links them instead: the Runtime writes it beside the request
  reference in its log line, and Studio stores it with the record.
- So one reference follows an applicant's request from the form to the decision record.

| | Reads and returns it | In errors | Passes it on |
| --- | --- | --- | --- |
| Studio | yes | yes (`requestId`) | not applicable: calls no other Donka service during a request |
| Runtime | **no** | **no** | not applicable: decision records go in batches, by decision id |
| Fieldkit | **no** | **no** | **no** |

- Runtime and Fieldkit: **fixed** in DNK-116 (Runtime) and DNK-116 (Fieldkit).

## 5. Error bodies

- An error answers JSON: `{"code": "…", "message": "…", "requestId": "…", "details": {…}}`.
- `code` is stable: once published, a code keeps its meaning and its spelling, because clients
  branch on it. `message` is a readable English sentence; clients translate from `code`.
  `details` is present when there is more to say (a field, a limit, a reason).
- New codes follow the style of the service's existing codes, so a client never sees two styles
  from one service.

| | `code` | `message` | `requestId` |
| --- | --- | --- | --- |
| Studio | yes, `UPPER_SNAKE` | yes | yes |
| Runtime | yes, `area.camelCase` (`evaluate.failed`) | **some** | **no** |
| Fieldkit | **no**: `{"error": "not_found"}` | **no** | **no** |

- Code styles: **kept.** Studio's and the Runtime's codes are published, and customers' systems
  read them. Rewriting them in one style would break those systems for no gain to them.
- Runtime `message` and `requestId`: **fixed** in DNK-116 (Runtime), added to every error.
- Fieldkit: **fixed** in DNK-116 (Fieldkit): `code` (its `error` value in capitals, so
  `NOT_FOUND`), `message` and `requestId` are added; `error` stays for the pages and clients
  that read it.

## 6. Versions and releases

- Every release has a semantic version, a changelog and a signed image (`cosign.pub` in each
  repository). The image carries `org.opencontainers.image.version`.
- `/version` (section 2) and `--version` (CLI) say the running version.

| | Version route or flag | Signed image |
| --- | --- | --- |
| Studio | `/version` | yes |
| Runtime | `/api/version` (section 2) | yes |
| Fieldkit | **none** (section 2) | yes |
| CLI | `--version` | not applicable: npm package with provenance |

## 7. Images

- Distroless base, running as `nonroot`, one port: Studio `8080`, Runtime `8080`,
  Fieldkit `8070`.
- No shell in the image, so no `HEALTHCHECK` instruction: Compose and Kubernetes probe
  `/health` and `/ready` from outside.

| | Base | User | Port |
| --- | --- | --- | --- |
| Studio | distroless `cc-debian13:nonroot` | `nonroot` | 8080 |
| Runtime | distroless `cc-debian13:nonroot` | `nonroot` (the base's default) | 8080 |
| Fieldkit | distroless `nodejs22-debian13:nonroot` | `nonroot` | 8070 |

No gap.

## 8. Languages

- What a person reads in a page or an email is offered in English and French, and the two
  catalogues are checked to match in CI.
- APIs answer English messages with stable codes (section 5); the page that shows the error
  translates it.

| | Pages and emails | Catalogues checked |
| --- | --- | --- |
| Studio | English and French | yes |
| Fieldkit | English and French | yes |
| Runtime | not applicable: an API | not applicable |
| CLI | English | not applicable |

- CLI: **kept** in English. Its output goes to CI logs, which teams read and search in English,
  and its messages are short. A French CLI would double the messages to maintain for little use.

## 9. One view of the installation

- `donka-admin doctor` and `./donka-local status` read `/ready` and `/version` of each service
  the installation runs, and print one line each, the same way:
  `fieldkit   0.2.1   ready` or `runtime   1.29.3   not ready: rules not loaded`.

| | Studio | Runtime | Fieldkit |
| --- | --- | --- | --- |
| `donka-admin doctor` | yes (its own checks) | **no** | **no** |
| `./donka-local status` | containers only | containers only | containers only |

- **Fixed** in DNK-116 (Studio), once the Runtime and Fieldkit answer the routes of section 2.

## 10. Checked in CI

Each repository's CI checks what can be checked:

- the three routes of section 2 answer as described;
- a log line is one JSON object with the fields of section 3;
- `X-Request-Id` is returned and an error body has `code`, `message` and `requestId`;
- every secret setting accepts `X_FILE`.

Each service's DNK-116 change added these tests next to its code; the tables below name them.

## Each service

The same findings, by service, as they stand once DNK-116 is done (2026-12-21). Each line names
the test that checks it in that repository's CI.

### Studio

| Rule | Status | Checked by |
| --- | --- | --- |
| 1. Settings | meets it | `config.rs` tests (`X_FILE` for each secret) |
| 2. Health, readiness, version | fixed: also at the root, `service` in `/version` | `tests/api.rs` |
| 3. Logs | fixed: JSON by default, one line per request in the standard's fields | `tests/log_format.rs` |
| 4. Request references | meets it | `tests/telemetry.rs`, `tests/log_format.rs` |
| 5. Error bodies | meets it | `tests/api.rs` |
| 6. Versions | meets it | `tests/api.rs` |
| 7. Images | meets it | image job |
| 8. Languages | meets it | catalogue check in the web tests |
| 9. One view | fixed: `doctor` and `donka-local status` read every service | `doctor` tests |

### Runtime

| Rule | Status | Checked by |
| --- | --- | --- |
| 1. Settings | meets it; unprefixed names kept | `secret_files` tests |
| 2. Health, readiness, version | fixed | `tests/it/standard.rs` |
| 3. Logs | fixed: one line per request, with `requestId` and `decisionId` | `tests/log_format.rs` |
| 4. Request references | fixed | `tests/it/standard.rs` |
| 5. Error bodies | fixed: `message` and `requestId` on every error; codes kept | `tests/it/standard.rs` |
| 6. Versions | fixed with rule 2 | `tests/it/standard.rs` |
| 7. Images | meets it | image job |
| 8. Languages | not applicable | |

### Fieldkit

| Rule | Status | Checked by |
| --- | --- | --- |
| 1. Settings | meets it | `server.test.ts` (`_FILE` settings) |
| 2. Health, readiness, version | fixed | `server.test.ts`, the service standard |
| 3. Logs | fixed: one line per request, with its route template and reference | `server.test.ts` |
| 4. Request references | fixed, passed to the Runtime and Studio | `server.test.ts` |
| 5. Error bodies | fixed: `code`, `message`, `requestId` beside `error` | `server.test.ts` |
| 6. Versions | fixed with rule 2 | `server.test.ts` |
| 7. Images | meets it | image job |
| 8. Languages | meets it | catalogue check |

### CLI

| Rule | Status | Checked by |
| --- | --- | --- |
| 1. Settings | fixed: `DONKA_TOKEN_FILE` | `pull.test.ts` |
| 6. Versions | meets it | |
| 8. Languages | English only, kept | |

## Order of the work

1. This page.
2. Runtime: routes, request references, error bodies, with tests.
3. Fieldkit: routes, logs, request references, error bodies, with tests.
4. Studio: JSON logs, `service` in `/version`, `doctor` and `donka-local status` reading every
   service.
5. CLI: `DONKA_TOKEN_FILE`.

DNK-117 then measures each service's limits against this common base.
