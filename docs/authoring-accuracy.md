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
merged into one list. The measure takes that list as confirmed, where an editor would correct it,
and the model drafts the decision with it as the input contract, exactly as an editor would get
it: the policy split into sections, the model's answer checked by Studio (the JDM graph, the engine, the proposal's own
scenarios, its sources) and the failures sent back to it, `DONKA_AUTHORING_ATTEMPTS` times at most.
Then:

| Measure | Meaning |
| --- | --- |
| Valid first / last | The proposal passed its checks at the first attempt, and at the last |
| Scenarios passed | The case's own scenarios, run on the proposed graph: the headline accuracy |
| Changes with a correct source | Changes citing a section that states a rule; the rest are the model's assumptions |
| Open points asked | Points the policy leaves open that came back as questions |
| Rule sections read | Sections that state a rule in which the reading found one |
| Data agreed | The scenarios' input fields that the reading's data name, case and separators aside |
| Reading calls | Calls the section-by-section reading made |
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
night on a small Ollama model (`qwen3:1.7b`, on the runner's CPU) and fails when a measure falls
more than 10 points below the baseline. A paid API is measured only by hand: the owner adds the
key as the `AUTHORING_EVAL_API_KEY` secret and the endpoint as the `AUTHORING_EVAL_URL`,
`AUTHORING_EVAL_API` and `AUTHORING_EVAL_MODEL` variables, then runs the workflow with
`provider: paid`.

## Results

Not measured yet. The tool, the set and the nightly run are in place (20 December 2026); the
first results, for `qwen3:1.7b`, `qwen3:8b` and a paid API, will be published here with their
date and model versions once they have run. Until then, no accuracy figure is claimed.
