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
| `outcome` | `favourable` \| `review` \| `unfavourable`, optional | The result Fieldkit showed, kept in clear for the queue's filters (DNK-81). |
| `branch` | string, 1–200, optional | The branch the applicant chose, when the form asks (DNK-81). |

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

## Call-back number

After the result, an applicant may leave a phone number for a call back (DNK-80). Fieldkit sends
it with the same token, only after the applicant ticked the portal's call-back consent:

```
POST /api/v1/intake/callbacks
Authorization: Bearer dnk_log_…
Content-Type: application/json

{ "reference": "FK-7Q2M", "phone": "+224 620 12 34 56",
  "consent": { "at": "2026-12-10T09:05:00Z", "text": { "en": …, "fr": … } } }
```

- `phone` holds 6 to 15 digits, an optional leading `+`, and spaces, dots, dashes or brackets.
- `consent` says when the applicant agreed (RFC 3339) and what they read; without it the number
  is refused.
- One number per request, within 24 hours of the result, from the request's environment.

| Status | Code | Meaning |
|---|---|---|
| `204` | | The number is kept with the request. |
| `400` | `INVALID_REQUEST` | Not a phone number, or no consent with its time and text. |
| `401` | `INVALID_TOKEN` | Missing, unknown or revoked token. |
| `404` | `REQUEST_NOT_FOUND` | No request with this reference in the token's environment in the last 24 hours. |
| `409` | `CALLBACK_TAKEN` | The request already has a number. |

The number and its consent are sealed in the request's payload, with the answers. Unless branch
staff open a file on the request (DNK-81), the number is erased after `DONKA_INTAKE_CALLBACK_DAYS`
(default 30); the request keeps when it was erased, and the erasure is audited
(`intake_callbacks.erased`, with how many went per project).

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
- Branch staff follow requests up in **Requests to follow up** (DNK-81): any member lists them
  (`GET /api/v1/projects/{project_id}/requests`), filtered by product, branch, result, status,
  owner and age, with no answer and no phone number; the list refreshes every 15 seconds.
- Editors and owners give a request to a member (`PUT …/requests/{request_id}/assignee`), log
  each call with its outcome and next appointment (`POST …/calls`) and move it through the
  statuses pre-qualified, contacted, in verification, complete and sent on, abandoned, not
  eligible (`PUT …/status`). In verification or sent on opens a file, which keeps the call-back
  number. Owners set rules that give new requests to a member by product and branch
  (`/api/v1/projects/{project_id}/assignment-rules`); the most specific rule wins. Each change is
  audited.
- A request still pre-qualified and not called after `DONKA_INTAKE_CONTACT_HOURS` (default 24)
  is flagged, and its owner, or the project's owners when nobody owns it, is emailed once.
