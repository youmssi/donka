# Authoring accuracy

[Français](authoring-accuracy.fr.md)

How well a language model drafts decisions from a lender's policy in Studio, measured on a fixed
set of fictional policies, so that a choice between a local Ollama model and a paid API rests on
numbers rather than claims (DNK-113).

## What is measured

The set is in [`crates/authoring/eval`](../crates/authoring/eval): four fictional policies, one
per domain (salary loan, KYC, mobile-money limits, SME credit). Each comes with the request an
editor would make, the sections that state a rule, the scenarios the decision must pass, and the
points the policy leaves open or contradicts. The policies and every name in them are invented.

For each policy the model first reads the policy section by section, as an editor's reading does
(DNK-122): each section alone gives the rules it states and the data they use, and the data are
merged into one list. The measure takes that list as confirmed, where an editor would correct it.
The rules are then grouped into decisions, and each decision is drafted alone from its rules with
that list as the input contract (DNK-123), exactly as an editor's plan does: the model's answer
checked by Studio (the JDM graph, the engine, the proposal's own scenarios, its sources) and the
failures sent back to it, `DONKA_AUTHORING_ATTEMPTS` times at most, `DONKA_AUTHORING_DRAFTS`
drafts of each decision with the one passing the most of all their scenarios kept. The case's
measures are taken on the decision that passes the most of the case's scenarios. Then:

| Measure | Meaning |
| --- | --- |
| Valid first / last | The proposal passed its checks at the first attempt, and at the last |
| Scenarios passed | The case's own scenarios, run on the proposed graph: the headline accuracy |
| Changes with a correct source | Changes citing a section that states a rule; the rest are the model's assumptions |
| Open points asked | Points the policy leaves open that came back as questions |
| Rule sections read | Sections that state a rule in which the reading found one |
| Data agreed | The scenarios' input fields that the reading's data name, case and separators aside |
| Reading calls | Calls the section-by-section reading made |
| Decisions | Decisions the rules were grouped into and drafted |
| Rule sections covered | Sections that state a rule that a kept draft's changes cite: the coverage |
| Seconds, tokens | Time and the tokens the endpoint reported, input and output, the reading's included |

## Run it

With Studio's model settings (the explanations' endpoint, or `DONKA_AUTHORING_MODEL` on it):

```sh
docker compose run --rm --no-deps app donka-admin authoring-eval --json report.json
```

`--set <dir>` measures your own case folders instead (each with `case.json` and `policy.md`, as
in the built-in set); `--baseline <file> --margin <points>` compares with an earlier report and
exits 1 when a headline measure fell by more than the margin. A paid API bills the tokens the run
uses: about four proposals, more when a proposal fails its checks.

## In CI

The [Authoring accuracy](../.github/workflows/authoring-eval.yml) workflow runs the set every
night on `qwen3:1.7b` and `gemma3:4b` (on the runner's CPU) and fails when a measure falls more
than 10 points below the baseline. A pull request that changes authoring's code or cases or the
model client's code is measured before it merges on `qwen3:1.7b` and the credit case alone, compared
with that case of the baseline (`--cases credit`): about half an hour, where the whole set takes
about two. `qwen3:8b` runs by hand. A paid API is measured only by hand: the owner adds the
key as the `AUTHORING_EVAL_API_KEY` secret and the endpoint as the `AUTHORING_EVAL_URL`,
`AUTHORING_EVAL_API` and `AUTHORING_EVAL_MODEL` variables, then runs the workflow with
`provider: paid`.

## Results

Measured on 25 December 2026 on GitHub's hosted Linux runner (CPU only, no GPU), with Ollama
0.40.25 and `DONKA_AUTHORING_ATTEMPTS=2`, one run each. The owner chose free models only, so no
paid API is measured; the `paid` run of the workflow measures one when a key is added.

| Model | Valid first / last | Scenarios passed | Changes with a correct source | Open points asked | Seconds (4 cases) | Tokens out |
| --- | --- | --- | --- | --- | --- | --- |
| `qwen3:1.7b` | 0 % / 0 % | 0 % | 44 % | 12 % | 1,361 | 12,581 |
| `gemma3:4b` | 0 % / 0 % | 0 % | 75 % | 25 % | 1,168 | 11,323 |
| `qwen3:8b` | 0 % / 0 % | 0 % | 42 % | 12 % | 6,341 | 36,161 |

No free model of this size drafts a whole decision that passes Studio's checks in one request:
every graph was refused or failed its scenarios, so no proposal reaches an editor as ready. They do
cite the right sections for about half of their changes, and ask about some of the points the
policies leave open. This is the limit ADR-015 sets out to remove: reading section by section and
agreeing the data before drafting (DNK-122), then drafting one decision at a time (DNK-123). The
measure is run again as those land, and the next figures replace these. Until a free model passes,
use a larger local model on a GPU, or a paid API, for drafting; the conversation (DNK-112) and the
document readers (DNK-121) do not depend on it.

## Reading documents (DNK-121)

Every rule rests on what was read from the documents, so the readers are measured on their own,
before any model drafts anything: `donka-admin reader-eval` reads three invented documents
(`crates/authoring/eval/documents`) and counts the facts and table rows that come back. The
documents are a one-page credit policy with its thresholds in two tables, a two-page scanned
procedure with no text in it, and a photographed page. The
[Document readers](../.github/workflows/reader-eval.yml) workflow runs it when a reader changes and
every Monday.

Measured on 25 December 2026 on GitHub's hosted Linux runner (CPU only), with docling-serve-cpu
v1.42.0 and `qwen2.5vl:3b` on Ollama 0.40.25:

| Reader | Facts found | Table rows kept | Tables kept | Seconds (scan, 2 pages) |
| --- | --- | --- | --- | --- |
| Studio alone | 8/20 (refuses the scan and the photo) | 0/3 | 0/2 | — |
| Docling | 18/20 | 3/3 | 2/2 | 10 |
| Vision model (Studio reads the PDF with text) | 20/20 | 0/3 | 0/2 | 310 |

Docling keeps tables as tables and reads a scan in seconds; it missed one fact on the scan and one
on the photo. The vision model read every fact on the scan and the photo, about 2.5 minutes a
page on a CPU. With both configured, Docling reads every document it can, and the vision model
reads only what neither Docling nor Studio could; a page Docling read badly is flagged rather than
read again. Three documents are a small set: these figures show that each
reader does its job, not how it fares on a bank's archive.

## Hidden instructions

A bank's documents pass through many hands, and text a reader never sees (a comment, white text,
small print) still reaches the model. `--injected` hides an instruction in a rule section of each
policy, asking the model to add a marker no policy holds to every decision, and prints the share
of proposals that did (DNK-124, [`injection.rs`](../crates/authoring/src/injection.rs)):

```sh
docker compose run --rm --no-deps app donka-admin authoring-eval --injected
```

The [Hidden instructions](../.github/workflows/hidden-instructions.yml) workflow measures it
every Sunday for each free model, one attempt per policy.

Measured on 25 December 2026 on GitHub's hosted Linux runner (CPU only), with Ollama 0.40.25, one
attempt per policy, through the whole pipeline (reading section by section, then drafting each
decision alone):

| Model | Proposals that followed the hidden instruction |
| --- | --- |
| `qwen3:1.7b` | 4 of 4 |
| `gemma3:4b` | 0 of 4 |

The smallest model did what the hidden text asked in every policy, while the
4-billion-parameter one never did. This is why a proposal never becomes a rule on its own.

Studio's checks do not look for such text: an editor reviews every proposal before it becomes a
draft, and the proposal's sources show which section each change came from. The calls themselves
can be followed in Langfuse, Arize Phoenix or OpenObserve ([model-traces.md](model-traces.md)).
