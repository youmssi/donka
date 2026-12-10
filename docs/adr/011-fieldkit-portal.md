# ADR-011: A Fieldkit portal on the organisation's own domain

- **Status:** accepted
- **Date:** 2026-12-10
- **Story:** DNK-99 to DNK-103
- **Builds on:** [ADR-009](009-fieldkit-web-from-the-release-contract.md),
  [ADR-010](010-fieldkit-stands-alone.md)

## Context

A bank offers several credit products (salary loans, business loans…), to clients and to people
who are not yet clients. It wants one address on its own domain, such as `credit.bank.example`,
where a visitor picks a product and answers its questionnaire, with nothing to build or deploy
beyond pointing the domain at Fieldkit. Fieldkit is also a product of its own (ADR-010) and needs
its own look, which each organisation adjusts to its brand.

shadcn/ui now ships a Questionnaire component (one question per screen, choices, typed answers,
skippable and conditional questions, keyboard shortcuts) and TanStack Form 1.33.6 ships form
groups for forms in several steps. Both fit Fieldkit's stack (ADR-004, ADR-005).

## Decision

1. **A portal per organisation.** Each organisation has a portal: its logo, a headline, sections
   (for example "Individuals" and "Businesses") and a card per form. A card opens the form's page
   (what will be asked, what will not, consent), then the questions, a summary of the answers to
   review, and the result or a thank-you with the reference. Each form also keeps a direct link,
   a QR code and an embed snippet.
2. **The Donka catalogue is published from Studio.** Which decisions appear in a Donka portal,
   under which section, in which order and with which summary is set in Studio on each
   decision's form and published with the release (`x-donka.form.catalogue`). Fieldkit is given a
   Donka project and shows every published decision that has a catalogue entry: a new product
   reaches the portal by publishing it. A Fieldkit form's catalogue entry is set in Fieldkit's
   editor.
3. **Two ways to present questions.** One question per screen with shadcn's Questionnaire, the
   default for the public and on phones; or pages of several questions with TanStack Form form
   groups, the default for the assisted mode. The form's owner chooses; the contract and the
   checks are the same.
4. **Conditional questions are part of the contract.** A question can depend on an earlier
   answer (`x-donka.when`, for example asked only of existing clients). Studio writes the
   matching `if`/`then` so the Runtime requires the question only when it applies: one setting,
   enforced by the form and by the Runtime. Whether the applicant is a client is an answer the
   rules use, decided in Donka, never in Fieldkit.
5. **Pointing a domain is enough.** Fieldkit serves the portal whose domain the request names.
   Hosted, the organisation adds the domain in Fieldkit, proves it with a DNS record and gets a
   certificate automatically. Installed by the organisation (DMZ or internal network), the
   domain is a setting and the organisation's proxy holds the certificate. Nothing is built per
   organisation.
6. **Fieldkit's own theme, the organisation's brand.** Fieldkit has its own shadcn style and
   palette, no longer Studio's. An organisation sets its logo, main colour, font, corner radius
   and light or dark; the server turns them into the theme's CSS variables and refuses a colour
   whose contrast would make text unreadable.

## Consequences

- A bank adds a product to its portal by publishing it in Studio; the portal needs no release of
  its own.
- The contract format gains `x-donka.when` and `x-donka.form.catalogue` (additive); Studio merges
  first, then the Runtime and Fieldkit read them.
- Fieldkit's form component is rebuilt on shadcn's Questionnaire and TanStack Form groups; the
  hand-written step logic goes.
- Hosting adds domain verification and certificate issuance to Fieldkit's hosted service.
