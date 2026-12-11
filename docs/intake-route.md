# Intake route

The intake route is how `fieldkit-server` sends Studio a request once the Runtime has answered a
form (DNK-93): the answers, who filled them, the consent and the decision. Like the decision-log
feed ([`decision-log-feed.md`](decision-log-feed.md)), it is a contract: changes are **additive
only**.

## Request

```
POST /api/v1/intake/requests
Authorization: Bearer dnk_log_…
Content-Type: application/json
```

- The token is a **decision-log token** for the environment whose Runtime Fieldkit calls, issued
  by a Studio administrator under **Runtimes** (name it after the Fieldkit installation). It is
  the only credential: no session cookie, no CSRF header. Fieldkit keeps it in its server's
  environment; the browser never sees it.

| Field | Type | Meaning |
|---|---|---|
| `releaseId` | uuid | The release that answered (the Runtime's `details.releaseId`). |
| `decisionKey` | string, 1–200 | The decision evaluated. |
| `decisionId` | uuid, optional | The decision record of the same evaluation (the Runtime's `X-Decision-Id`). |
| `reference` | string, 1–200 | The code Fieldkit gave the applicant. A request sent again with it is stored once. |
| `mode` | `self_service` \| `assisted` | The applicant alone, or a branch agent with the client. |
| `answers` | object | The answers, as the Runtime evaluated them. |
| `result` | JSON, optional | What the Runtime answered. |
| `consent` | object, optional | `{ "at": ISO-8601, "text": { "en": …, "fr": … } }`: when the applicant agreed, and what they read. |
| `agent` | object, optional | `{ "name": …, "email": … }`: the agent who filled the form (assisted mode). |
| `locale` | `en` \| `fr`, optional | The language of the link back; English when left out. |

`answers`, `result`, `consent` and `agent` weigh at most 256 KiB together.

## Answer

`200` with where a member opens the request:

```json
{ "id": "…", "link": "https://studio.bank.example/fr/projects/request/?p=credit-pme&r=…" }
```

| Status | Code | Fieldkit… |
|---|---|---|
| `400` | `INVALID_REQUEST` | keeps the answers and shows the reference; the request needs fixing. |
| `401` | `INVALID_TOKEN` (missing, unknown or revoked) | keeps the answers; an administrator issues a new token. |
| `409` | `REFERENCE_TAKEN` | another request has the code; a new code is issued. |
| `422` | `RELEASE_NOT_PUBLISHED` | the release was never published to the token's environment with this decision. |
| `5xx`, no answer | | keeps the answers, says Studio will receive them, and sends them again with the same reference. |

## In Studio

- The request's project is the one whose release answered. `answers`, `result`, `consent` and
  `agent` are encrypted together like a decision record (AES-256-GCM under
  `DONKA_DECISION_LOG_KEY`, the request id as associated data); `donka-app decision-log reseal`
  moves them to a new key with the records.
- Any project member opens a request (`GET /api/v1/projects/{project_id}/requests/{request_id}`,
  the page **Request** under the decision log); each opening is audited
  (`intake_request.viewed`). The page links to the decision record when there is one.
- The retention purge removes requests with the records of their time
  (`DONKA_DECISION_LOG_RETENTION_DAYS`); its audit event says how many went.
- Following requests up (a queue, assignment, calls) is DNK-81.
