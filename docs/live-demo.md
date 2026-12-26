# The live demo: runbook

The public demo runs Studio, the Runtime and Fieldkit together on free plans (DNK-105). This
runbook sets it up in stages. Each stage can be deployed and checked before the next one starts.
Stages 1 to 6 connect the three products. Stage 7 opens the demo to visitors. Stages 8 and 9
cover daily operation.

Every stage uses these released versions. Deploy them together, never `latest`:

| Product | Image | Signed with |
| --- | --- | --- |
| Studio | `ghcr.io/youmssi/donka-studio:0.3.0` | `cosign.pub` of `youmssi/donka` |
| Runtime | `ghcr.io/youmssi/donka-runtime:1.29.3` | `cosign.pub` of `youmssi/donka-runtime` |
| Fieldkit | `ghcr.io/youmssi/fieldkit:0.2.1` | `cosign.pub` of `youmssi/fieldkit` |

All three images are public, so Koyeb pulls them without a registry secret. Check a signature
before the first deployment of a new version:

```bash
cosign verify --key cosign.pub --insecure-ignore-tlog ghcr.io/youmssi/fieldkit:0.2.1
```

Secrets are entered by their holder in each platform's own secret store. They never go in a
repository, an issue, a chat or this document. Where a step says "store it as a secret", that
means the platform's secret field, not a plain variable.

## Overview

```
visitor ──► wake page (Vercel) ──► Studio (Koyeb A) ──► Neon: database donka
                                        │  publishes releases
                                        ▼
                                  Cloudflare R2 bucket
                                        │  read every 5 s
                                        ▼
Fieldkit (Koyeb C) ──── decisions ──► Runtime (Koyeb B) ── records ──► Studio
        │                                                                ▲
        └──────────── requests sent (intake) ────────────────────────────┘
        └── Neon: database fieldkit
Documentation and sites: Vercel
```

| Piece | Platform | Free plan limits that matter |
| --- | --- | --- |
| Documentation, sites, wake page | Vercel (Hobby) | Non-commercial use; never sleeps |
| Studio | Koyeb, account A | One free instance per organisation: 512 MB, 0.1 vCPU, sleeps after 1 hour idle |
| Runtime | Koyeb, account B | Same |
| Fieldkit | Koyeb, account C | Same |
| Databases | Neon (Free) | 0.5 GB per project; compute suspends after 5 minutes idle and resumes on connection |
| Release storage | Cloudflare R2 | 10 GB; 1 million Class A operations a month (each Runtime listing is one) |
| Outgoing mail | A transactional mail service with a free SMTP plan | Studio needs SMTP for password setup |

The fallback for any Koyeb service is a Render free web service. It is configured the same way,
with two differences: it sleeps after 15 minutes idle, and its disk is erased at each deploy,
which the demo does not depend on.

## Stage 0: accounts and who holds them

Write this table into the owner's private notes, not into the repository.

| Account | Holder | Gives access to the owner by |
| --- | --- | --- |
| GitHub `youmssi` | Owner | — |
| Vercel | Owner | — |
| Neon | Owner | — |
| Cloudflare (R2) | Owner | — |
| Koyeb organisation A (Studio) | Friend A | Inviting the owner as a member of the organisation |
| Koyeb organisation B (Runtime) | Friend B | The same |
| Koyeb organisation C (Fieldkit) | Friend C | The same |
| Mail service | Owner | — |

Each friend creates the account themselves, with their own email and their own password, and
invites the owner. Nobody shares a password. If an organisation on the free plan cannot invite
members, the holder makes the changes of stages 4 to 6 themselves, following this runbook, with
the owner reading along.

Choose one region for everything and keep it: Koyeb **Frankfurt** with Neon **AWS Europe
Central 1 (Frankfurt)**. A database far from its service adds its round trip to every query.

## Stage 1: the documentation on Vercel

The documentation site holds every release's guides, its API references and its PDFs. Building it
needs the product repositories, Rust and Chromium, which Vercel's own builder does not have. So
the `donka-docs` repository builds it in GitHub Actions (its **Deploy** workflow) and Vercel only
serves the result.

1. In Vercel, **Add New → Project**, import `youmssi/donka-docs`. Leave the build settings as
   they are: the repository turns Vercel's Git builds off, so the first build is skipped.
2. Note two IDs, neither of them secret: the team's ID (`team_…`, team **Settings → General**)
   and the project's ID (`prj_…`, project **Settings → General**).
3. In Vercel, **Account Settings → Tokens → Create**, scoped to that team only, named
   `donka-docs deploy`. It is shown once.
4. In `youmssi/donka-docs` on GitHub, **Settings → Secrets and variables → Actions**:
   - variables `VERCEL_ORG_ID` (the team's ID) and `VERCEL_PROJECT_ID` (the project's ID);
   - secret `VERCEL_TOKEN`: the token, entered by the Vercel account's holder.
5. Run the **Deploy** workflow by hand from the repository's **Actions** tab (about a quarter
   of an hour). Check that the home page and one guide open, in English and in French, and that
   the version menu lists every release.
6. Optional: add the domain under the project's **Settings → Domains** once the owner has one.

Every push to `develop` then rebuilds and redeploys the documentation.

## Stage 2: the databases on Neon

1. Create a project `donka-demo`, PostgreSQL **18**, region Frankfurt. Studio refuses to start
   on an older major version.
2. In the project's `main` branch, create two roles, `donka` and `fieldkit`, and two databases
   owned by them, `donka` and `fieldkit`.
3. Copy each role's connection string with **Connection pooling off**. The host must not end in
   `-pooler`. Studio and Fieldkit run migrations and keep session state, which a transaction
   pooler breaks. Keep `?sslmode=require` at the end.
4. Keep the `main` branch for the seed. Stage 7 creates a child branch `demo` from it after
   Studio's first start, and that branch is what the nightly reset rewinds. Until then the
   services use `main`.

The two connection strings are secrets: the owner pastes them into Koyeb in stages 4 and 6.

## Stage 3: release storage on Cloudflare R2

1. **R2 → Create bucket**: `donka-demo-releases`, location hint **Western Europe**, Standard
   storage class. Near the Runtime in Frankfurt, its listings answer faster.
2. **R2 → Manage API tokens**, two tokens scoped to that bucket only:
   - `studio-demo`: **Object Read & Write**;
   - `runtime-demo`: **Object Read only**.
   Each shows an access key ID and a secret access key once; keep them for stages 4 and 5.
3. Note the S3 endpoint shown on the bucket: `https://<account id>.r2.cloudflarestorage.com`.
   It is not a secret.

The Runtime lists the bucket every 5 seconds while it is awake. That is at most about 520,000
Class A operations a month, under the free million, and far fewer while it sleeps.

## Stage 4: Studio on Koyeb, account A

**Before:** generate the keys on the owner's computer, never in a shared place:

```bash
openssl rand -base64 32   # decision-log key
openssl rand -base64 32   # person-index key
openssl rand -base64 32   # second-step key
```

The artifact signing key is an Ed25519 key that `donka-admin init` makes. Run it once in an
empty folder on the owner's computer, take two values from it, then delete the folder:

```bash
mkdir /tmp/donka-keys && cd /tmp/donka-keys
docker run --rm -u "$(id -u):$(id -g)" -v "$PWD:/install" -w /install \
  ghcr.io/youmssi/donka-studio:0.3.0 donka-admin init --yes
cat secrets/artifact_signing_key          # Studio's DONKA_ARTIFACT_SIGNING_KEY (secret)
grep ARTIFACT__PUBLIC_KEY runtime.env     # the Runtime's ARTIFACT__PUBLIC_KEY (public)
cd / && rm -rf /tmp/donka-keys
```

**Service.** **Create service → Web service → Docker**:

| Field | Value |
| --- | --- |
| Image | `ghcr.io/youmssi/donka-studio:0.3.0` (a version, never `latest`) |
| Instance | Free, Frankfurt |
| Port | 8080, HTTP, public |
| Health check | HTTP `GET /api/v1/health` on 8080 |
| Name | `donka-studio`; its address is `https://donka-studio-<org>.koyeb.app` |

**Variables.** Values marked *secret* go in Koyeb secrets, referenced from the variable.

| Variable | Value |
| --- | --- |
| `DATABASE_URL` | *secret*: the `donka` connection string from stage 2 |
| `DONKA_DB_MAX_CONNECTIONS` | `5` |
| `DONKA_PUBLIC_URL` | The service's `https://…koyeb.app` address |
| `DONKA_BOOTSTRAP_ADMIN_EMAIL` | The owner's address: the first administrator |
| `DONKA_DEFAULT_LOCALE` | `en` or `fr` |
| `DONKA_DEMO` | `true`: at the first start, the retail-credit pack is imported, released and deployed to staging |
| `DONKA_DEMO_BUREAU_KEY` | *secret*: a key made with `openssl rand -base64 32`. Studio serves the fake credit bureau at `/demo-bureau`, and the demo project's connector calls it there |
| `DONKA_STORAGE_URL` | `s3://donka-demo-releases` |
| `DONKA_STORAGE_ENDPOINT` | The R2 endpoint from stage 3 |
| `DONKA_STORAGE_REGION` | `auto` |
| `DONKA_STORAGE_ACCESS_KEY_ID` | *secret*: `studio-demo` access key ID |
| `DONKA_STORAGE_SECRET_ACCESS_KEY` | *secret*: `studio-demo` secret access key |
| `DONKA_DECISION_LOG_KEY` | *secret*: first generated key |
| `DONKA_PERSON_INDEX_KEY` | *secret*: second generated key |
| `DONKA_SECOND_STEP_KEY` | *secret*: third generated key |
| `DONKA_ARTIFACT_SIGNING_KEY` | *secret*: the signing key |
| `DONKA_SMTP_URL` | *secret*: `smtps://<user>:<password>@<host>:465` from the mail service |
| `DONKA_SMTP_FROM` | `Donka demo <demo@…>`, an address the mail service lets you send from |
| `DONKA_DECISION_LOG_RETENTION_DAYS` | `30` |
| `RUST_LOG` | `warn,donka_app=info` |

There is no licence file, so Studio runs in evaluation, and releases cannot reach production.
The demo uses staging only.

**First start.**
1. Deploy, then read the service's logs. Studio applies its migrations, sets up the demo
   project, and prints a one-time password-setup link (`setup-password`).
2. Open the link, choose the password, turn on the second sign-in step, name the organisation
   (`Donka demo`). This is the owner's administrator account; visitors never use it.
3. Check: `GET /api/v1/health` answers, and the retail-credit project shows a release deployed to
   staging.

**The fake credit bureau.** The retail-credit pack's connector calls a fake credit bureau. The
Docker install runs it as its own service. On Koyeb, Studio serves it when `DONKA_DEMO_BUREAU_KEY`
is set, and the demo project's connector then calls `https://<studio address>/demo-bureau/report`.
The key must be set before Studio's first start: the address is written into the demo project
then. Without the key, the decisions that call the bureau fall back to "not checked", and the
pack's other decisions work.

## Stage 5: the Runtime on Koyeb, account B

**In Studio first,** as the administrator:
1. Under **Runtimes**, click **New token** for **staging**, named `Demo Runtime (Koyeb)`. It is
   the decision-log token, and it is shown once.
2. In the retail-credit project, under **Runtime tokens**, click **New token** for **staging**,
   named `Fieldkit demo`. Callers send this token to the Runtime. It is shown once, stage 6 uses
   it, and it reaches the Runtime with the next artifact Studio publishes.

**Service.** Web service, Docker image `ghcr.io/youmssi/donka-runtime:1.29.3`, Free, Frankfurt, port 8080 HTTP public, health check `GET /api/health`.

| Variable | Value |
| --- | --- |
| `PROVIDER__TYPE` | `S3` |
| `PROVIDER__BUCKET` | `donka-demo-releases` |
| `PROVIDER__PREFIX` | `staging/` |
| `PROVIDER__REGION` | `auto` |
| `PROVIDER__ENDPOINT` | The R2 endpoint |
| `PROVIDER__FORCE_PATH_STYLE` | `true` |
| `PROVIDER__ACCESS_KEY_ID` | *secret*: `runtime-demo` access key ID |
| `PROVIDER__SECRET_ACCESS_KEY` | *secret*: `runtime-demo` secret access key |
| `ARTIFACT__PUBLIC_KEY` | The public key from stage 4 |
| `DECISION_LOG__URL` | `https://<studio address>/api/v1/decision-log/records` |
| `DECISION_LOG__TOKEN` | *secret*: the decision-log token |
| `CONNECTORS__ALLOWED_HOSTS` | Studio's host, without `https://` |
| `CONNECTORS__HOSTS__BUREAU_API_KEY` | Studio's host: the only host the bureau key may be sent to |
| `DONKA_SECRET_BUREAU_API_KEY` | *secret*: the same value as Studio's `DONKA_DEMO_BUREAU_KEY` |

**Check:**
- `GET /api/health` answers.
- The Runtime's log names the retail-credit project and reports no refused artifact. A refused
  artifact means `ARTIFACT__PUBLIC_KEY` does not match Studio's signing key.
- A decision evaluated with the access token answers.
- A minute later, that decision is in Studio's decision log.

If Studio is asleep, the Runtime keeps the record and sends it when Studio answers again.

## Stage 6: Fieldkit on Koyeb, account C

**On its own first.** Fieldkit can run before Studio and the Runtime exist: the image carries a
demonstration form, a salary loan pre-qualification with fictional answers. Create the service
below with only two variables, `FIELDKIT_FORMS` set to
`[{"key":"demo","file":"/app/examples/demo.json"}]` and `FIELDKIT_FREE_PLAN` set to `true`. Check
that `GET /api/health` answers, that the page lists the form, and that sending it shows a
reference. Answers are dropped: nothing is stored or sent. Once stages 4 and 5 are done, replace
`FIELDKIT_FORMS` with the Donka form and add the variables below; the image stays the same.

**In Studio first,** under **Runtimes**, click **New token** for **staging**, named
`Fieldkit demo`. This is a second decision-log token. Fieldkit sends the requests to Studio with it.

**Service.** Web service, Docker image `ghcr.io/youmssi/fieldkit:0.2.1`, Free, Frankfurt, port
8070 HTTP public, health check `GET /api/health`. Generate its sign-in secret with
`openssl rand -base64 32`.

| Variable | Value |
| --- | --- |
| `FIELDKIT_DATABASE_URL` | *secret*: the `fieldkit` connection string from stage 2 |
| `FIELDKIT_AUTH_SECRET` | *secret*: the generated value |
| `FIELDKIT_PUBLIC_URL` | The service's `https://…koyeb.app` address |
| `FIELDKIT_PUBLIC_HOSTS` | The same host, without `https://` |
| `FIELDKIT_MODES` | `self_service` |
| `FIELDKIT_RUNTIME_URL` | The Runtime's address |
| `FIELDKIT_RUNTIME_TOKEN` | *secret*: the Runtime access token from stage 5 |
| `FIELDKIT_STUDIO_URL` | Studio's address |
| `FIELDKIT_STUDIO_TOKEN` | *secret*: the `Fieldkit demo` decision-log token |
| `FIELDKIT_SMTP_URL` | *secret*: the same mail service as Studio |
| `FIELDKIT_MAIL_FROM` | The same sender |

**Check the whole journey by hand:**
1. Open Fieldkit and send a request with fictional answers.
2. Fieldkit shows the Runtime's answer.
3. In Studio, the request appears under the project's requests, and the decision appears in the
   decision log with the same reference.

At this point the three products run connected, with the owner's account only.

## Stage 7: open it to visitors

Each step names the setting it needs.

| Step | Needs |
| --- | --- |
| Free-plan notice | `DONKA_FREE_PLAN=true` on Studio and `FIELDKIT_FREE_PLAN=true` on Fieldkit: the sign-in page and the form say the service may take a minute to wake up. Unset on every customer installation, so it is never shown there |
| Demo sign-in | `DONKA_DEMO_VISITORS=true` on Studio (with `DONKA_DEMO=true`) adds **Try the demo** on the sign-in page. It signs the visitor into one shared account, `visitor@demo.invalid`, an editor of the demo project who is not an administrator. No sign-up and no email. That account has no password, cannot turn on a second step, and gets no password reset, so no visitor can lock out the next one |
| Wake page | `apps/wake` in this repository, set up as below. It wakes the three services, shows each one's progress, and sends the visitor to Studio once all three answer (`?to=fieldkit` sends them to the forms instead) |
| Nightly reset | The **Public demo** workflow (`.github/workflows/demo.yml`), at 02:23 UTC, rewinds the Neon `demo` branch to the seed (`main`) and restarts Studio and Fieldkit. The Runtime keeps running: it holds no data |
| Journey check | The same workflow, every six hours and after the reset, runs `scripts/check-demo.mjs`. It waits for the three services to wake, signs in with **Try the demo**, sends the first Fieldkit form with answers from a test scenario of the pack, and finds the decision in Studio's decision log by its reference. A failure names the link that broke, and GitHub emails the repository's watchers. Run it by hand after each deployment |

**Set up the wake page.** In Vercel, import this repository as a second project, `donka-demo`:

| Field | Value |
| --- | --- |
| Root directory | `apps/wake` |
| Framework preset | Other, with no build command |
| Production branch | `main` |
| `WAKE_STUDIO_URL` | Studio's `https://…koyeb.app` address |
| `WAKE_RUNTIME_URL` | The Runtime's address |
| `WAKE_FIELDKIT_URL` | Fieldkit's address |

None of these values is secret. The page asks each service's health route from its own
function (`/api/status`), so the services need no cross-origin setting. Open the project's
address: all three lines turn to **Ready**, then the page opens Studio. Link to this page, not
to Studio, from the site and announcements.

To create the seed branch: once Studio's first start is done (stage 4) and before any visitor,
create the branch `demo` from `main` in Neon. Point `DATABASE_URL` and `FIELDKIT_DATABASE_URL`
at the `demo` branch's connection strings, and never write to `main` again.

**Set up the workflow.** It does nothing until `DEMO_STUDIO_URL` is set. In the repository's
settings, under Secrets and variables, Actions, the owner adds these variables. None of them is
secret:

| Variable | Value |
| --- | --- |
| `DEMO_STUDIO_URL`, `DEMO_RUNTIME_URL`, `DEMO_FIELDKIT_URL` | The three services' addresses |
| `NEON_PROJECT_ID` | The `donka-demo` project's ID (Neon, project settings) |
| `NEON_DEMO_BRANCH_ID` | The `demo` branch's ID (`br-…`) |
| `KOYEB_STUDIO_SERVICE_ID`, `KOYEB_FIELDKIT_SERVICE_ID` | Each service's ID, from its page in Koyeb |

The reset needs three tokens. Each holder creates the token in their own account and enters it
themselves as a repository secret. No one else sees it, and it never goes through a chat or a
file:

| Secret | Who enters it | Where it is created |
| --- | --- | --- |
| `NEON_API_KEY` | The Neon holder | Neon, account settings, API keys |
| `KOYEB_STUDIO_TOKEN` | Holder A | Koyeb organisation A, settings, API |
| `KOYEB_FIELDKIT_TOKEN` | Holder C | Koyeb organisation C, settings, API |

Only a repository administrator can add a secret. A holder who is not one types the value
into the owner's **New repository secret** form, for example during a screen share, so the token
is never written down or sent. To check the setup, run the workflow by hand with **Rewind the demo**
ticked. Both jobs should pass.

The reset rewinds the databases only. Releases a visitor deploys to a non-production environment
stay in the R2 bucket until the next deployment to that environment replaces them. Production
needs a second person's approval, so a visitor can never change what the demo's forms are
answered with.

## Stage 8: measure and publish

On each Koyeb service, after a night of normal use, read **Metrics**: peak memory against
512 MB, and the time from the first request after sleep to the first answer. Publish both in the
demo section of the documentation. A service that passes 400 MB at peak is a warning to act on
before launch.

## Stage 9: operate

**Deploy a new version.**
1. Read the release notes. When the artifact format or the Runtime's API changes, the Runtime
   goes first.
2. In each Koyeb service, change the image tag to the new version and redeploy.
3. Run the journey check.
4. Never use `latest`: a tag that moves cannot be rolled back.

**Roll back.** Redeploy the previous tag. Studio's migrations only move forward. If a release's
notes say a migration cannot run backwards, restore the Neon branch to its state before the
deploy (Neon keeps a short history on the free plan) at the same time.

**Rotate a secret.** Create the new value where it comes from:
- R2 tokens and mail service passwords: in that service.
- Decision-log and access tokens: in Studio.
- Keys: with `openssl`.

Then replace the Koyeb secret and redeploy the service. Check that the journey works, then
revoke the old value. Studio's keys follow `docs/install.md`, section 5: the previous key goes
in `DONKA_DECISION_LOG_PREVIOUS_KEYS` or `DONKA_SECOND_STEP_PREVIOUS_KEYS` until the records
are resealed.

**Reset the demo by hand.** Run the **Public demo** workflow with **Rewind the demo** ticked.
Without the workflow:
1. In Neon, reset the `demo` branch from its parent.
2. Redeploy Studio, then Fieldkit.
3. Run the journey check: `node scripts/check-demo.mjs`, with the three `DEMO_*_URL` variables.

**When someone stops holding an account.** The owner moves that service to a new holder:
1. The new holder creates their own Koyeb organisation.
2. They follow the stage of that service, with new tokens issued in Studio.
3. Once the journey check passes, the old tokens are revoked.
