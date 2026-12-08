# DDD steps 08 to 10 fan out per bounded context

The upstream DDD process says "do not fan steps out in parallel", because 1
conversation writes 1 step file at a time. In a fleet, steps 08 (`define`),
09 (`code`) and 10 (`contracts`) are the longest steps, and each bounded
context is designed on its own once DDD Gate 2 has fixed the contexts. horch
replaces the serial rule for these 3 steps.

`ddd plan` emits 1 context task per bounded context of
`03-decompose/decompose.json` and 1 merge task that the task ledger blocks
on all of them. A context task writes only `<step>/contexts/<ctx>.json` (and
an optional `<step>/contexts/<ctx>.md`) and passes
`ddd <step> check-context <dir> --context <ctx>`. The merge task runs
`ddd <step> merge <dir>`, which joins the partial files in sorted context
order into the canonical step JSON, then finishes the step markdown, marks
the step done and passes `ddd validate --step <step>`.

## Consequences

- 2 context tasks never write the same file, so they land without
  conflicts. Only the merge task writes the step JSON and `manifest.json`.
- `ddd validate` allows a `contexts/` folder in steps 08, 09 and 10.
- The steps still run in order: the task ledger blocks step 09 on the merge
  task of step 08, and step 10 on that of step 09.
- Cross-context consistency is checked once, by the merge worker, and not
  by each context worker.
