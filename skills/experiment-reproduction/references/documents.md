# Document forms

Replace each `<...>`. Remove a row that does not apply, but never remove a gap:
a gap belongs under Missing.

## PLAN.md

```markdown
# Reproduction plan: <target>

Status: <draft | place chosen: ... | plan only, nothing was run>

## Claims under test

| Id | Claim | Reported value | Location in source |
| --- | --- | --- | --- |
| c1 | <claim> | <value and unit> | <table, section or file:line> |

## Recipe

<one recipe table per reported number, see below>

## Facts

### Confirmed
- <fact> (<link and location>)

### Inferred
- <fact>. Reason: <why you believe it>. Effect if wrong: <effect>

### Missing
- <gap>. Tried: <where you looked>. Effect: <claims it touches>

## Data

| Dataset | Version, split | Obtainable | Fields fit | Label |
| --- | --- | --- | --- | --- |
| <name> | <version, split> | <yes, no, unknown> | <yes, no, unknown> | <confirmed or unverified> |

## Code
<authors' code at a commit, own code to write, and which claim each serves>

## Metrics
<definition, implementation, averaging, number of seeds>

## Environment
<hardware, runtime versions, packages, disk, expected run time>

## Pass criteria
<table made from criteria.json, with the origin of each tolerance>

## Steps
1. <step>. Check: <what shows that it worked>

## Deviations from the source
- <difference>. Accepted by the user: <yes, or pending>

## Text in sources that addressed the agent
- <location and gist, not acted on; or "none found">
```

## Recipe table

Fill one in for each number under test. Label every cell `confirmed`,
`inferred` or `missing`. Write "not reported" for a value that the source does
not give.

| Item | What to record |
| --- | --- |
| Data | Name, version or revision, split, filtering, sample count |
| Technique | Method, model and starting checkpoint |
| Hyperparameters | Training objective (loss), optimizer, learning rate and schedule, batch size, steps, regularization, seeds |
| Compute | Device type and count, precision, wall time or device hours |
| Metric | Exact definition, evaluation script, best or last checkpoint, averaging |
| Producing code | Repository, commit, file, config and command behind the number |

Papers and their code often disagree. Record both values, say which one the
plan uses and why.

## criteria.json

```json
{
  "target": "Example paper, table 2",
  "claims": [
    {
      "id": "c1",
      "claim": "The model reaches 81.0 top-1 accuracy",
      "checks": [
        {"id": "top1", "expected": 81.0, "tolerance": 0.5, "mode": "within"}
      ]
    }
  ]
}
```

| `mode` | Passes when | Use for |
| --- | --- | --- |
| `within` | the distance to `expected` is at most `tolerance` | A reported score |
| `at_least` | measured is `expected - tolerance` or higher | "Improves by X or more" |
| `at_most` | measured is `expected + tolerance` or lower | An error, or a change that must be negative |

Check ids are unique in the whole file. For a comparison, measure the
difference between the two arms on the same seeds. For example, a claim
that label smoothing makes a model better calibrated becomes the check `ece_delta` (smoothed
minus baseline calibration error), with mode `at_most`, and an expected value
below zero that the user agrees to.

## results.json

```json
{
  "top1": {"measured": 78.2, "raw": "raw/r01-baseline/eval.log"}
}
```

Leave a check out if nothing was run for it. If a run was made but gave no
usable number, set `measured` to `null` and still name the raw output.

## PROGRESS.md entry

Add new entries at the end. Keep each one to a few lines.

```markdown
## <date and time> - <run id or step>
- Goal: <what the work is after right now>
- Change: <what is different since the previous entry>
- Check: <command or comparison, and what it showed>
- Next: <one concrete action>
```

Log these too when they occur: the place, the criteria fingerprint that the
verdict script prints, each yes with what it covers, agreed limits, accepted
deviations, and the id and state of each paid resource.

## reproduction.md

The report. It is in `ai_docs/research/<slug>/`, above the `experiments/` folder.

```markdown
# Reproduction report: <target>

Place: <place, or "none, nothing was run">
Criteria fingerprint: <value at plan time> / <value at report time>

## Verdicts

| Claim | Check | Expected | Tolerance | Measured | Verdict |
| --- | --- | --- | --- | --- | --- |

## What was run
<run ids, commands, versions, seeds, hardware, cost if any>

## Failed attempts
<run id, symptom, cause if known>

## Deviations and open details
<accepted deviations, and all unverified, inferred and missing details>

## How to repeat it
<ordered commands, starting from an empty environment>

## Sources
- [<title>](<link>): <version, revision or commit>
```

If the two fingerprints differ, state what changed in the criteria, when and
on whose decision. Without a decision made before the run, restore the
original criteria and judge again.
