# Verification at the branch

When an applicant comes to the branch, an account officer checks their documents and the core
banking data, and the release decides again on the verified values (DNK-82). The gaps with what
the applicant declared online are kept: above a threshold, the request goes to review. A
screening runs first; a match sends the request to compliance without telling the applicant. An
override needs a reason and, when the product asks for it, a second person. A pre-assessment
sheet exports it all to PDF.

Studio itself calls no outside service: the request's environment's Runtime evaluates the lookup,
the screening and the verified values, with the connectors and secrets it holds
([ADR-014](adr/014-verification-through-the-runtime.md)).

## Set up

1. Give Studio each Runtime's address, as Studio reaches it:

   ```
   DONKA_RUNTIME_URL_STAGING=http://runtime-staging:8080
   DONKA_RUNTIME_URL_PRODUCTION=http://runtime:8080
   ```

   Unset, requests of that environment cannot be verified. The Compose installations
   (`docker compose`, `donka-admin init`, `./donka-local`) already point Studio at their staging
   Runtime, `http://runtime:8080`.

2. In the project, add the decisions verification uses, and publish a release that holds them:

   - **A customer lookup** (optional). It reads `customerNumber` and answers the customer's known
     fields shaped like the form's answers, for example
     `{ "applicant": { "monthlyIncome": 380000 } }`, or `{ "found": false }`. A connector node
     calls the core banking system; OAuth2 and mutual TLS are supported (DNK-63).
   - **A screening** (optional). It reads the verified values and answers `{ "hit": true }` when
     the applicant matches a sanctions or politically exposed persons list, through the bank's
     connector.

3. Under **Requests to follow up**, an owner opens **Verification settings**, chooses the product
   (the form's decision) and sets the documents asked for (each required or not, with an expiry
   date or not), the gap that sends a request to review (10 % by default), whether an override
   needs a second person, and the lookup and screening decisions. Saving issues the token Studio
   calls the Runtime with: *Studio verification*, listed with the project's Runtime tokens. If it is
   revoked, saving the settings again issues a new one.

## Verify a request

On the request, the **Verification at the branch** card:

1. **Find in core banking**: the customer number fills in the fields the core banking system
   knows. A number that finds nobody changes nothing.
2. **Documents**: tick each document received and give the expiry date where it has one. An
   expired document counts as missing.
3. **Verified values**: each declared value, prefilled, with the declared one under it.
4. **Evaluate the verified values**: the screening runs, then the release.
   - A screening match: **Sent to compliance**. The release is not asked, and only an owner can
     override it. The applicant is not told: Studio never answers Fieldkit about a request.
   - A number further from the declared one than the gap allowed, a value that differs, or a
     required document missing or expired: **To review**.
   - Otherwise: **Passed**.

   The request moves to *in verification*, which opens a file (the call-back number is kept).
5. **Override**: the result to keep and why. With a second person, it waits for another member,
   who confirms it.
6. **Pre-assessment sheet (PDF)**: the declared and verified data, the gaps, the screening, the
   result per criterion, the releases used online and at the branch, the documents and the
   override.

Viewers read a verification; editors and owners verify. Each step is audited:
`verification_settings.changed`, `intake_customer.looked_up` (without the number),
`intake_documents.recorded`, `intake_request.verified`, `intake_request.screening_hit`,
`intake_request.overridden`, `intake_override.confirmed`, `intake_sheet.exported`.

## What is kept, and where

What was verified (the customer number, the core banking answer, the verified values, the
documents, the screening, the verified result, the gaps and the override's reason) is sealed with
the request's answers, under the decision-log key. Only where the verification stands, who
verified and who overrode are stored in clear. The request, its verification included, goes with
the decision log's retention. The Runtime records each evaluation in the decision log under the
request's reference.

## API

| Route | Who |
|---|---|
| `GET /api/v1/projects/{project_id}/verification-settings` | Any member |
| `PUT /api/v1/projects/{project_id}/verification-settings` | Owners |
| `POST /api/v1/projects/{project_id}/requests/{request_id}/verification/lookup` | Editors, owners |
| `PUT /api/v1/projects/{project_id}/requests/{request_id}/verification/documents` | Editors, owners |
| `POST /api/v1/projects/{project_id}/requests/{request_id}/verification` | Editors, owners |
| `POST /api/v1/projects/{project_id}/requests/{request_id}/verification/override` | Editors, owners |
| `POST /api/v1/projects/{project_id}/requests/{request_id}/verification/confirm` | Editors, owners, not the one who overrode |
| `GET /api/v1/projects/{project_id}/requests/{request_id}/verification/sheet?language=fr` | Any member |

The verification comes back with the request (`GET …/requests/{request_id}`, audited). Errors
say what to do: `RUNTIME_NOT_CONFIGURED`, `VERIFICATION_TOKEN_MISSING`,
`VERIFICATION_TOKEN_REFUSED`, `DECISION_NOT_SERVED`, `LOOKUP_NOT_CONFIGURED`,
`RUNTIME_UNAVAILABLE`, `EVALUATION_REFUSED`, `NOT_OVERRIDABLE`, `NOTHING_TO_CONFIRM`,
`SECOND_PERSON_NEEDED`.
