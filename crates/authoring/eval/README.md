# Authoring evaluation set (DNK-113)

Four fictional policies, one per pack domain. Each folder holds:

- `policy.md`: the policy, as a lender would write it, with the data it names for the request and
  the answer;
- `case.json`: the request an editor would make, the sections that state a rule, the scenarios the
  decision must pass, and the points the policy leaves open or contradicts.

`donka-admin authoring-eval` runs the set against the configured model (the set is built into
the binary; `--set` reads folders like these). [docs/authoring-accuracy.md](../../../docs/authoring-accuracy.md)
says what is measured and holds the published results. `baselines/` holds a committed report per
model the nightly run compares with, when one has been agreed. The policies and every
name in them are invented. Change a case only with a reason in the commit, since published
results compare against this set.
