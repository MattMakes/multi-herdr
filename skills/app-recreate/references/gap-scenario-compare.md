# Scenario compare

## Design

`recreate scenario-compare --task C --reference FILE --candidate FILE [--json]`
compares 2 runs of 1 web scenario step by step. The reference is a run
against the outside app. The candidate is a run against the internal app.
Both are `C/runs/<scenario-id>/scenario.json` files that `web scenario` wrote.

Inputs. Each file and its capture are read through their records in A, with
the checks of `standin build`: schema, redaction, task id, at most 64 MiB, at
most 64 levels of JSON. A run has at most 200 steps.

Refusals, exit 2, no record:

- the task has no `web.origin` in `C/task.json`;
- a file is outside `C`, has no record in A, or differs from its record;
- the reference and the candidate are the same run, or have another `name`;
- the first `navigate` step of the reference is not on `web.origin`;
- a `navigate` step of the candidate is on `web.origin`.

The record is `C/scenario-compare/<reference-id>_<candidate-id>.json`
(schema `scenario-compare`), written with `authority.record` under
`state.transition`. It holds:

- `reference` and `candidate`: the path, the SHA-256 of the scenario file and
  of its capture;
- `name`, `units`: the scenario name and the clean id of its capability;
- `normalization`: `version`, the `rules` text and their `sha256`;
- `steps`: 1 row per aligned step, with `result` `same`, `different` or
  `unknown`, the 5 aspects `status`, `network`, `text`, `accessibility` and
  `screenshot`, and `page_check`;
- `alignment_failures`: each step index in 1 run only (`reference-only`,
  `candidate-only`) or with another action or inputs (`step-mismatch`);
- `counts` and `status`: `different` with 1 difference or 1 alignment
  failure, else `unknown` with 1 unknown, else `same`.

An aspect is `same`, `different`, `unknown` (with a reason) or `absent` (not
in either run). A step is `different` when 1 aspect differs, else `unknown`
when 1 aspect is unknown, else `same`.

Exit 0 the status is `same`, 1 the record holds a difference, an unknown or
an alignment failure, 2 a refusal.

Page checks. `standin replay --bundle FILE --task C` reads the
scenario-compare records of the task. A bundle row `assert`, `missing`,
`not-recorded` becomes `checked` (`page-compared`) only when all of these
hold, else it stays `missing` with the reason:

- each recorded scenario of the task reads (`scenario-refused`);
- exactly 1 recorded scenario that starts on `web.origin` has the units and
  the step actions of the bundle scenario (`ambiguous-scenario`);
- a record of that reference exists, and its 4 digests and its rules digest
  are current (`no-comparison`);
- in the newest such record, the step is a page check, its result is `same`
  and its `text` is `same` (`page-differs`).

Not done: see the end of this file.

## Use

The controller runs both commands. A clean role cannot read `C`, so a writer
or a reviewer runs `standin replay` without `--task`, and a DOM assert stays
`missing` there.

1. The operator acquires the web task with 2 origins: the outside app and the
   internal app, for example `--allow-origin http://127.0.0.1:8080`.
   `web scenario` refuses a URL outside `web.allowed_origins`.
2. Run 1 scenario file on the outside app, and the same steps on the internal
   app: 2 `recreate web scenario` runs with the same `name`.
3. Compare them:

```
recreate scenario-compare --task C \
  --reference C/runs/w-1000000000000001/scenario.json \
  --candidate C/runs/w-2000000000000002/scenario.json
```

   stdout: `{"artifact": ".../C/scenario-compare/w-1000000000000001_w-2000000000000002.json",
   "status": "same", "steps": 2, "same": 2, "different": 0, "unknown": 0, "unaligned": 0}`.
   `--json` prints the whole record.
4. `recreate standin replay --bundle K/standin/bundle.json --task C`. Each
   result has `pages`: 1 row `{index, state, reason}` per DOM assert. A
   checked page row leaves `missing`, and it counts as a checked step for the
   gap `no-checked-step`. A record that the replay cannot trust is named on
   stderr and counts as no comparison.

GATE 2 applies the same rule to the scenarios of each web unit. A skipped
record is named in a note of the `standin-replay` check. `recreate next`
offers `scenario-compare` for each outside run with a DOM assert step and no
current record, with the newest internal run of the same `name`.

The auditor or the analyst reads `steps` and `alignment_failures` to find
the behavior that the internal app does not have yet.

## Limits

- 200 steps per run, 64 MiB per scenario or capture file, 8 MiB per record
  that the replay reads, 1000 scenario and record files per task, 20 listed
  transactions per side and step (`only_counts` holds the totals).
- Accessibility text uses the 3 attributes that a capture keeps: `role`,
  `aria-label` and `placeholder`. A capture holds no accessibility tree.
- A screenshot compares by its SHA-256. 2 apps rarely draw the same pixels,
  so leave `screenshot` off a step that must be a page check.
- A body that changes per run (a time, a random id) is a network difference.
  No rule removes volatile values.
- A truncated DOM, a lost capture record, a step without evidence and a
  screenshot without a digest are `unknown`, never `same`.

## Not done

- A bundle scenario names no source run. It binds to the 1 current outside
  run with the same units and the same step indexes and actions. Reason: no
  new record format. 2 such runs make the binding `ambiguous-scenario`.
- No storage assert becomes a page check. Reason: the comparison does not
  compare storage snapshots, so it cannot prove a storage condition.
- No visual tolerance for screenshots. Reason: the standard library has no
  PNG decoder that this task can trust, and a tolerance is a guess.
- No volatile-value rule for bodies. Reason: a rule that drops values can
  hide a real difference. The operator can record both runs with the same
  seed data instead.
- The comparison does not run the scenario itself. Reason: only `web`
  commands drive Chrome.
