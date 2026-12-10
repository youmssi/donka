# ADR-010: Fieldkit stands alone; Donka is one source and one destination

- **Status:** accepted
- **Date:** 2026-12-10
- **Story:** DNK-93, DNK-95 to DNK-99
- **Amends:** [ADR-009](009-fieldkit-web-from-the-release-contract.md), points 2 and 4

## Context

ADR-009 made Fieldkit Web a form drawn from a release published in Studio. The owner wants more
from it: Fieldkit must be usable on its own, in the way Tally is, by organisations that have no
Donka at all, while a Donka customer keeps the "nothing configured twice" path.

That needs three things Fieldkit does not have today: a way to describe a form that does not come
from Studio, a place to send answers other than the Runtime, and the screens a form owner uses to
build a form and read its responses.

## Decision

1. **A form has a source and destinations.** A form's definition comes from one source:
   - a *Fieldkit form*, stored by Fieldkit and edited in its editor;
   - a *JSON Schema file* with `x-donka` hints, the format Donka contracts already use;
   - a *Donka release*, read from the Runtime as ADR-009 describes.

   Each submission goes to one or more destinations: Fieldkit's own response store, a signed
   webhook, or the Donka Runtime and Studio intake route. The form definition stays the draft-07
   JSON Schema with `x-donka` hints whatever the source, so the core library, the form and the
   checks do not change with it.
2. **A Fieldkit form is built in Fieldkit.** ADR-009 point 2 still holds for a Donka release: its
   form is configured in Studio and nowhere else, and the editor shows it read-only. Any other
   form is built in Fieldkit's visual editor: questions dragged into order, grouped into pages,
   with labels, help, choices, required flags and limits in English and French.
3. **Fieldkit keeps responses for its own forms.** ADR-009 point 4 still holds for Donka
   forms: follow-up stays in Studio. A Fieldkit form's responses are stored by `fieldkit-server`
   and read in a table, filtered and exported to CSV, for the retention period set on the form.
4. **Accounts and workspaces.** A form owner signs in to Fieldkit with an email and a password
   or the organisation's OpenID Connect provider. Forms belong to a workspace; members are
   owners or editors. Respondents never need an account.
5. **PostgreSQL.** `fieldkit-server` stores accounts, workspaces, forms, versions and responses
   in PostgreSQL, like Studio. A server that only serves Donka releases runs without a database,
   as it does today.
6. **Sharing.** Every published form has a public link and an embed snippet (an iframe that
   resizes to the form). Publishing a form creates a version; a response records the version it
   answered.
7. **Reuse before building.** The interface uses shadcn/ui components and TanStack Form as
   published (ADR-004, ADR-005), copied from Studio's `components/ui` where Studio already has
   them; a component is written only when neither offers it. Drag and drop uses an existing
   library (dnd-kit), not a hand-made one.

## Consequences

- Fieldkit becomes a product in its own right, MIT-licensed, that a Donka customer and an
  organisation without Donka install the same way.
- The Donka path loses nothing: a release still publishes its form, and Studio still owns the
  follow-up of Donka requests.
- `fieldkit-server` gains a database, sign-in, and the duties that come with stored personal
  data: retention, export, deletion and an audit of who read what.
- DNK-72 keeps XLSForm import and export only; its standalone criterion moves to DNK-95.
