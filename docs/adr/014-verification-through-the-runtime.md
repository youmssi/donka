# ADR-014: Studio verifies a request at the branch through the environment's Runtime

- **Status:** proposed
- **Date:** 2026-12-25
- **Story:** DNK-82

## Context

At the branch, an account officer checks the applicant's documents and the core banking data.
The pilot requirements (CA-06 to CA-09, CR-01, CR-02, AV-03) ask that the release decide again on
the verified values, that the gaps with what the applicant declared online be kept and send the
request to review above a threshold, that a screening (sanctions, politically exposed persons)
run through the bank's connector before the evaluation, and that an override need a reason and,
when configured, a second person.

Three of these need an outside service: the core banking lookup, the screening and any connector
the decision itself calls. Studio never calls an outside service: its engine answers connector
nodes from mocks or from what they answered at the time (DNK-17). The Runtime holds the
connectors, their secrets and the hosts they may reach (DNK-63, DNK-84). ADR-001 couples Studio and
the Runtime through release artifacts and the decision-log feed only, so that decisions keep
flowing when Studio is down.

## Options considered

1. **Studio evaluates the verified values with its own engine.** Pros: no new coupling. Cons:
   connector nodes would answer from mocks, so the lookup, the screening and a bureau check would
   be fake; or Studio would need every connector secret, which breaks DNK-84. Refused.
2. **Fieldkit runs the verification in its assisted mode.** Pros: Fieldkit already calls the
   Runtime. Cons: the officer's queue, calls and file are in Studio (DNK-81); the gaps, the
   documents and the override would live in two places, and Fieldkit is usable without Donka
   (ADR-010). Refused.
3. **The Runtime pulls verification jobs from Studio**, as it pulls releases. Pros: keeps the
   network direction Runtime to Studio. Cons: a queue, a polling loop and a result route in both
   services for an interactive step an officer waits on. Kept as the way out if a bank forbids
   Studio from reaching the Runtime.
4. **Studio asks the request's environment's Runtime, with a token Studio issues.** The Runtime
   evaluates the lookup decision, the screening decision and the product's decision, as for any
   caller, and records each evaluation in the decision log under the request's reference.

## Decision

Option 4.

- An installation gives Studio each Runtime's address (`DONKA_RUNTIME_URL_STAGING`,
  `DONKA_RUNTIME_URL_PRODUCTION`). Unset, requests of that environment cannot be verified; nothing
  else changes.
- When an owner saves a product's verification settings, Studio issues a Runtime token named
  *Studio verification* for each configured environment that has no live one, through the
  existing token route (it re-publishes the environment so the Runtime accepts it). Its value is
  sealed with the decision-log key, like a record, and re-sealed by `decision-log reseal`. It is
  listed with the project's tokens and revoked there; saving the settings again issues a new one.
- The lookup, the screening and the product's evaluation are decisions in the project, published
  in its releases. The lookup answers the customer's fields shaped like the request's answers
  (or `found: false`); the screening answers `hit: true` on a match.
- What was verified is sealed in the request's payload with its answers; only where the
  verification stands is stored in clear, for the queue.
- A screening match stops there and sends the request to compliance. Nothing is ever sent back to
  the applicant, so they are not told.

## Consequences

- Decisions still flow without Studio: the Runtime does not depend on Studio for this. Studio
  depends on the Runtime for verification only, and says so when it cannot reach it.
- Every connector call keeps happening in the Runtime, with its secrets and its allowed hosts.
- The verified evaluation uses the release the Runtime serves at that moment, which may be newer
  than the one that answered online; the sheet names both.
- A bank that forbids Studio from reaching its Runtime needs option 3 first.
