# ADR-008: Compare Studio performance on matching hardware

- **Status:** accepted
- **Date:** 2026-10-31
- **Story:** DNK-67

## Context

The reference is GitHub's standard 4-vCPU, 16-GB runner. Three runs of the same commit measured
3,000 requests per case, with zero errors and all absolute targets met. GitHub assigned AMD
EPYC 7763, AMD EPYC 9V74 and Intel Xeon Platinum 8573C processors. A shared mean would reject
four unchanged-code cases at the agreed 20% margin. Larger samples do not make different
processor models comparable. The measured values and sources are in [the performance guide](../performance.md).

## Options considered

1. **A baseline per CPU model** — retain standard GitHub runners and compare matching hardware.
   New hardware requires a measured profile before CI can run a relative comparison.
2. **One fixed reference runner** — control the hardware, with a dedicated runner to provision
   and maintain.
3. **One mean across the assigned models** — would make the agreed gate reject observed normal
   runs. Increasing the margin would change the chosen regression policy.

## Decision

Keep the standard runner and the 20% p95 margin. Studio baselines match CPU model, virtual
core count, architecture and Node major version, as well as sample settings and actual corpus
size. CPU names ignore case and redundant whitespace. Each recorded model uses the pooled
p95 of its own three 1,000-request rounds, not a mean with other hardware models.

Always enforce zero errors and the absolute targets, including individual rounds. When exactly
one complete profile matches the hardware and sample, CI applies the relative regression gate.
Unknown hardware reports that the relative comparison was skipped after enforcing the absolute
targets. A known hardware profile with a different sample, missing metric or duplicate matching
profile fails. Local measurements without a comparable profile report that they checked only
the absolute targets.

## Consequences

- A CPU assigned by GitHub cannot silently borrow another model's baseline. New hardware is
  visible in the check notice and artifact, and remains subject to all absolute targets.
- Adding a model requires reviewing its complete measurement and provenance, recording a
  profile, and validating through CI. Existing values are not raised to conceal a regression.
- Matching a CPU model does not eliminate host-load or scheduling variation. Revisit the
  reference runner if measurements on matching profiles still cannot support the 20% policy.
- This decision changes the measurement gate; application APIs and database modules are
  unaffected. Runtime throughput baselines retain their existing policy (amended below).

## Amendment, 2026-11-04 (DNK-67)

A documentation-only change failed the gate: replay p95 6.13 ms against the matching
4.36 ms profile, while the same code had passed on `develop`. Matching profiles did not
support a pure 20% margin on measures of a few milliseconds. With the owner's agreement, a
case now fails above the larger of its baseline plus 20% and its baseline plus 5 ms
(`margin_floor_ms` in `docs/performance.json`). The margin, the profiles and the absolute
targets are unchanged.

## Amendment, 2026-11-05 (DNK-67)

The Runtime's maximum-throughput baseline was one mean across whichever processors GitHub
assigned. A documentation-only change measured 3,020/s for kyc-risk-rating on an AMD EPYC 7763
against that 3,800/s mean, below its 20% margin, while the model's own seven runs ranged from
3,020 to 3,956/s. With the owner's agreement, the Runtime follows this decision too: one
throughput profile per CPU model, core count and architecture, each the mean of that model's CI
runs (`baseline.runtime.profiles`, runs listed in `source.runs`). In CI, a processor without a
profile fails after its results are saved; the margin and the targets are unchanged.

## Amendment, 2026-11-05: averaged profiles and a 10 ms floor (DNK-67)

A second documentation-only change failed: the newest-records search measured 20.17 ms on an
Intel Xeon 8573C against that model's 15.08 ms profile, taken from a single calibration run,
while the same search measured 19 to 22 ms on every other model and on that model's later runs.
With the owner's agreement, each Studio profile is now the mean of its CPU model's CI runs
(`source.runs`), and the floor is 10 ms: a case fails above the larger of its baseline plus 20%
and its baseline plus 10 ms. Every unchanged-code run recorded so far passes with at least 5% to
spare; the absolute targets are unchanged.

## Amendment, 2026-11-16 (DNK-88)

GitHub's `ubuntu-latest` pool assigned an Intel Xeon 8370C and, on rerun, an Intel Xeon 6975P-C;
neither had a matching Studio or Runtime profile. These runs met the absolute performance
targets, but CI failed before it could make a valid relative comparison. The owner chose to keep
the standard runner and skip only the relative comparison when no hardware profile matches.
Studio and Runtime now emit an explicit CI notice and preserve the full report artifact for an
unprofiled machine. All absolute targets and error checks still apply. A matching profile still
uses the existing 20% regression margin (and Studio's 10 ms floor); known hardware with a
different sample or an incomplete or ambiguous profile still fails closed. No baseline values or
margins were changed.

## Amendment, 2026-12-11: the Intel 8573C Studio profile from all its runs (DNK-67)

The Intel Xeon 8573C Studio profile was the mean of four runs, two of them on an unusually fast
instance (status search 21.6 and 23.3 ms). Two later runs failed against it: the develop → main
promotion measured 39.59 ms and the intake route 40.81 ms for the status search, against a limit
of 39.52 ms, while every other model stayed within its own profile on the same code. With the
owner's agreement, the profile is now the mean of all 19 runs recorded on that model, from the
saved `performance` artifacts: the status search 34.19 ms (from 29.52) and the newest records
19.84 ms (from 18.0). Every one of the 19 runs passes against it, the closest with 7.6% to spare.
The margin, the floor, the absolute targets and the other profiles are unchanged.

## Amendment, 2026-12-26: the Runtime against its latest release on the same machine (DNK-125)

On 25 December 2026 the Runtime gate failed twice on unchanged code. The second time, every
decision measured about 30% under the AMD EPYC 9V74 profile, while the same Runtime build had
measured normally on other runs within the hour: a matching processor model did not make two
runners equally fast, as this decision foresaw. With the owner's agreement, CI now measures the
latest released Runtime on the same machine right after the candidate and fails a decision whose
median throughput is more than 30% below the release's. The margin, the absolute targets and the
error checks are unchanged. When the release cannot be measured, CI says why and falls back to
the per-model profiles, which stay as recorded. Studio latency keeps its per-model profiles.

On the 0.4.0 release commit the same day, the first two decisions measured on the candidate reached
68% and 80% of the release and the next three 99 to 105%, on code that had passed fourteen runs.
A decision below the margin is now measured again on the candidate after the release, and keeps
the faster median. The margin and the error checks are unchanged.
