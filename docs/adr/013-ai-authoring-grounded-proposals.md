# ADR-013: AI authoring proposes grounded, engine-checked changes that the owner accepts

- **Status:** proposed
- **Date:** 2026-12-20
- **Story:** DNK-109 to DNK-114

## Context

The delivery plan's Phase 2 workflow (approved 2026-10-20, confirmed 2026-10-25) has an assistant
draft decision graphs, tables, expressions, input contracts and scenarios from a project's
procedures and policies, and a chat that explains and revises rules, forms and mappings. The owner
accepts every change before it reaches the editable draft; the existing version, release and
production-approval workflow is unchanged.

On 2026-12-20 the owner chose how models are reached: **Ollama on the customer's machine** (free,
data stays on the server) and **a paid API the customer plugs in** (Anthropic's Messages API or
any OpenAI-compatible service). Studio already speaks both protocols for explanations (DNK-19,
`crates/explain`); Ollama serves the OpenAI-compatible one.

Forces:

- A bank cannot let a model change a rule unseen: every proposal must be readable as a diff,
  traceable to the paragraph it comes from, and rejected or accepted by a person.
- A language model makes mistakes, more so a small local one. Accuracy must be measured on a
  fixed set, per model, and published, not assumed.
- The decision engine is the only judge of what a graph does (ADR-003). A proposal that the
  engine refuses, that breaks the input contract or fails a scenario must be caught before the
  owner sees it as valid.
- Some installations have no internet access: Ollama must be enough, with lower accuracy said
  plainly.

## Options considered

1. **The model edits the draft directly** (tool calls on the draft). Pros: fewest steps. Cons:
   breaks the approved workflow (owner acceptance first), hard to audit, a wrong edit is in the
   draft before anyone reads it. Refused.
2. **Proposals checked by the engine, accepted by the owner** — the model answers a structured
   proposal (JDM changes, contract fields, scenarios, questions, source references); Studio
   validates it with the engine, the contract checker and the scenarios, asks the model to
   correct what failed a bounded number of times, then shows the diff with each change's
   sources and check results. Accepting applies it to the draft as the owner's edit, audited.
   Pros: matches the workflow, the engine stays the judge, measurable. Cons: more code (proposal
   store, diff view, checks loop).
3. **A separate AI service** beside Studio. Pros: independent scaling. Cons: a new deployable
   for one installation per customer, a second permission model; the plan says no AI-authoring
   service is created. Refused.

## Decision

Option 2, inside Studio as a module crate `crates/authoring`, on one language-model client shared
with explanations:

- **One model setting.** The endpoint, protocol, model and key already configured for
  explanations (`DONKA_EXPLAIN_*`, `donka-admin init --explain`) serve authoring; an optional
  `DONKA_AUTHORING_MODEL` names a different model on the same endpoint. The client moves to a
  shared crate used by `explain` and `authoring`, with structured JSON answers. The module can be
  turned off like the others (`donka-admin modules`).
- **Grounding.** Authoring reads only the project's document library (DNK-110): versioned
  documents, split into sections with page and heading references, under project permissions.
  Every proposed change cites the sections it comes from; a change without a source is shown as
  the model's assumption. Missing or conflicting requirements become questions, not guesses.
- **Checks before the owner sees it.** Each proposal is parsed against the JDM schema, loaded by
  the engine through `DecisionRuntime`, its contract checked (DNK-37), and the project's
  scenarios plus the proposal's own run in the simulator. Failures go back to the model with the
  errors, at most `DONKA_AUTHORING_ATTEMPTS` times (default 3); what still fails is shown failed.
- **Acceptance.** Nothing is applied until an editor accepts the whole proposal or part of it;
  the draft then changes as their edit, with the proposal, its sources and its check results in
  the audit log. Releases and production approval are unchanged.
- **Measured accuracy.** A fixed evaluation set (DNK-113) of fictional policies with the expected
  decisions and scenarios is run per model; results (valid proposals, scenarios passed, sources
  cited, questions raised where the policy is silent) are published, and CI runs it nightly on a
  small Ollama model so a regression shows.

## Consequences

- Customers with no internet use Ollama; the documentation states the measured gap with paid
  models so they choose knowingly.
- Studio gains a proposal store, a document store and a diff view; the jdm-editor fork is not
  changed (ADR-004): the diff is Studio's own view over two graphs.
- Model answers are personal-data free by construction (policies, not applicants); documents
  can still be confidential, so they follow project permissions and never leave the configured
  endpoint.
- Revisit when a model reaches a published accuracy where fewer checks would do, or when the
  Phase 3 policy-document editor arrives.
