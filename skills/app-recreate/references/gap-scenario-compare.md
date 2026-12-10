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
- `counts` and `status`: `same` only with 0 differences, 0 unknowns and 0
  alignment failures.

An aspect is `same`, `different`, `unknown` (with a reason) or `absent` (not
in either run). A step is `different` when 1 aspect differs, else `unknown`
when 1 aspect is unknown, else `same`.

Exit 0 the status is `same`, 1 the record holds a difference, an unknown or
an alignment failure, 2 a refusal.

Page checks. `standin replay --bundle FILE --task C` reads the
scenario-compare records of the task. A bundle row `assert`, `missing`,
`not-recorded` becomes `checked` (`page-compared`) only when all of these
hold, else it stays `missing` with the reason:

- exactly 1 recorded scenario of the task has the units and the step actions
  of the bundle scenario (`ambiguous-scenario`);
- a record of that reference exists, and its 4 digests and its rules digest
  are current (`no-comparison`);
- in the newest such record, the step is a page check, its result is `same`
  and its `text` is `same` (`page-differs`).

Not done: see the end of this file.
