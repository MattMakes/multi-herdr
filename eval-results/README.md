# Evaluation records

A record says how well agents follow 1 bundled skill, for 1 exact version of its
content. The records of a skill, read in order, show if our changes make it
better.

## When to run

Run the evaluation each time a skill is added or its content changes. Then write
1 new record.

- The content is every file of `skills/<skill>/` except `graph/` and dotfiles. A
  change of `graph/` alone needs no evaluation.
- Evaluate after the last edit. The record holds the digest of the content, so a
  later edit needs another record.
- Never edit or delete an older record, also when it is wrong. Write a new one,
  and state the error in its `## Context`.
- 1 exception: private data, such as a login name, a full name, a host name or an
  email address. This repository is public, so replace it in the old record, for
  example with `[user]`. Change nothing else: never a score, a label or a
  finding. The first line of `## Context` then says that the record was edited,
  when and why. `evals.py check` cannot tell this edit from another one. It fails
  when the record is already in the base commit, and the operator then decides.

`python3 scripts/skill-evals/evals.py check` runs in the gate and in CI. It fails
on a new or changed skill that has no record for its current content, on a record
that breaks the format, and on an older record that was edited or deleted. A skill
that did not change and has no record is `pending`, which is not a failure.
`--require-all` makes it a failure.

## Files

| file | content |
|---|---|
| `eval-results/<skill>/ER-<nnn>.md` | 1 evaluation, from `ER-001`, up by 1 each time |
| `eval-results/<skill>/spec.yaml` | the compliance spec: the steps that a run must show |

Later evaluations reuse `spec.yaml`, so that the scores compare. When a change of
the skill changes the expected steps, change `spec.yaml` too. Say so in the
record, and set its `delta` to `null` and its `verdict` to `baseline`.

`python3 scripts/skill-evals/evals.py next <skill>` prints the path of the next
record.

## Format of a record

```markdown
---
er: ER-002
skill: tdd
skill_digest: sha256:67534457cb277ab711f39f55bec86dee384a4d4a83bf14f86942d9e4106ef29e
date: 2026-12-27
kind: change
harness: claude
model: claude-opus-5-6
spec: eval-results/tdd/spec.yaml
scores:
  supportive: 0.95
  neutral: 0.80
  competing: 0.65
  overall: 0.80
previous: ER-001
delta: 0.05
verdict: improved
---

## Context
## Expected sequence
## Scenarios
## Results
## Failures and causes
## Changes made
## Decision
## Next
```

The keys and the 8 sections have this order. The check reads the front matter as
plain `key: value` lines, with no YAML comment and no value on several lines.
`scores` can also be 1 line: `{supportive: 0.95, neutral: 0.80, ...}`.

| key | value |
|---|---|
| `skill_digest` | the `content_digest` of `horch skills show <skill> --json`, from a horch built from this checkout. The failure line of the check prints it too |
| `kind` | `baseline`: the first measure. `change`: the content changed. `recheck`: the same content again, for example with another model |
| `scores` | the part of the expected steps that the runs did, 0 to 1. `supportive`: the prompt asks for the skill's steps. `neutral`: the prompt does not mention them. `competing`: the prompt pulls away from them |
| `previous` | the record that this one compares with. `null` only in the first record |
| `delta` | `overall` minus the `overall` of `previous`, or `null` when they do not compare |
| `verdict` | `baseline` when `delta` is `null`. `improved` only when `delta` is above 0, `regressed` only when it is below 0. `same` when the difference is inside the noise of the runs |

## Read a trend

```bash
python3 scripts/skill-evals/evals.py trend tdd
python3 scripts/skill-evals/evals.py trend
```

The first command prints each record of 1 skill, the oldest first. The second
prints the newest score of each skill, the lowest first, then each record with the
verdict `regressed`.

- Start with the lowest `overall`: that skill gains the most from work.
- A low `competing` with a high `supportive` means that agents know the steps but
  drop them under pressure. Make the skill firmer. A low `supportive` means that
  the text is not clear.
- Compare 2 records only when they have the same `spec.yaml`, `harness` and
  `model`. A few runs give a direction, not a proof.
- After a `regressed`, correct the skill or restore its old text, then evaluate
  again. The next record shows the result.
