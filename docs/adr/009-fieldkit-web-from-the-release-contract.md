# ADR-009: Fieldkit Web draws its forms from the published release

- **Status:** accepted; points 2 and 4 amended by [ADR-010](010-fieldkit-stands-alone.md)
- **Date:** 2026-12-09
- **Story:** DNK-93

## Context

Fieldkit is Donka's open-source form product ("Fieldkit by Donka", separate repository,
server-side Runtime calls only; see the product decisions in this folder's README). The first
bank pilot needs two things from it: applicants who learn online, without documents, whether they
are likely eligible (DNK-80), and branch staff who fill the same questionnaire with a client in
front of them and carry on with the file (DNK-81, DNK-82).

The field-collection baseline agreed on 2026-10-25 (offline first, GPS, photos, signatures,
device encryption, a decision on the device) describes a different product: agents working
without a network. The pilot does not need it, and building it first would delay the portal by
months.

Everything a form needs already exists in Studio. A release's input contract (DNK-37) holds the
fields, their types, allowed values and required set, with `x-donka` labels and help in English
and French; the Runtime validates every request against that contract; the CLI already pulls it
per release (DNK-38). Studio's form hook (DNK-44, ADR-005) is the field set Fieldkit reuses.

## Decision

1. **One product, two modes, two installations.** Fieldkit Web has a *self-service* mode (an
   anonymous applicant on a phone or a computer) and an *assisted* mode (a signed-in branch agent
   filling the form with the client). The same software is installed either behind the bank's DMZ
   on a bank subdomain, or on the internal network only, where only the assisted mode is offered.
2. **Nothing is configured twice.** A Fieldkit form is chosen by product and drawn from the input
   contract of the release published in Studio: labels, help, allowed values, required fields and
   validation come from it. What only a form needs (the order of questions in steps, the labels of
   each allowed value, the wording of results, the bank's name and colours) is defined in Studio
   next to the contract and published with the release. A rule change publishes a new form.
3. **`fieldkit-server` is the only part that talks to Donka.** A small service in the `fieldkit`
   repository, shipped as a signed image, serves the form, limits requests, issues reference codes,
   records consent, calls the Runtime with the token it alone holds, and sends each request to one
   dedicated Studio route that feeds the branch queue (DNK-81). The browser never holds a Runtime
   token or reaches Studio. From the DMZ only these two flows enter the internal zone.
4. **Follow-up happens in Studio, not in Fieldkit.** The analyst's queue, the full result with
   each criterion, the declared answers, the release version and the audit trail are Studio's
   (decision log, replay, audit). Fieldkit stays light and keeps no file of its own beyond what
   `fieldkit-server` needs until delivery.
5. **No desktop executable.** No Tauri or Electron build: a browser on the bank's network serves
   the internal installation, and Fieldkit may be installed as a progressive web app. A desktop or
   mobile build is reconsidered only for the offline field product.
6. **The offline field product comes later.** "Fieldkit Terrain" (offline sync and conflicts,
   device encryption, GPS, photos, signatures, device management, the decision on the device
   through the engine's WebAssembly build, XLSForm) is a later story, started when a customer
   needs it. Its first deliverable will be proof that the WebAssembly engine returns the same
   decisions as the Runtime.
7. **Licence and stack.** MIT, like the Runtime and the CLI. React with shadcn/ui and TanStack
   Form, as ADR-004 and ADR-005 decided; a minimal, step-by-step experience in the spirit of Tally.

## Consequences

- The pilot's portal needs no form designer: publishing the prêt aux salariés release in Studio
  is what publishes its questionnaire.
- Studio gains a small presentation block on the contract and one inbound route for requests;
  both are versioned with the release and covered by its approval.
- The result an applicant sees is indicative and never a decision; a reason marked confidential
  (for example anti-money-laundering) is never shown, and an unfavourable result is worded
  neutrally (DNK-80).
- A bank that refuses Internet exposure still uses Fieldkit in branches, with no other software.
- The `fieldkit` repository follows the playbook (AGENTS.md, CI, signed images, release-please)
  from its first commit.
