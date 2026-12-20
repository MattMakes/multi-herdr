# Lane C: complexity

Question: is each function simple to follow?

## Commands

```
LC doctor
LC analyze --file <path> [--file <path>]... --out $WORK/c.json [--config <path>]
```

- `LC` is `python3 -I <skill folder>/lanes/complexity/complexity_lane.py`.
- Run it inside the git work tree. Output paths are relative to the git root.
- The lane runs the analyser that ships with horch. It finds the analyser folder in this order: `--analyser <dir>`, the variable `HUMANIZE_CODE_ANALYSER`, then `complexity-sweep/` next to `horch` on `PATH`. It needs `node`.
- Config: `--config` applies to every file. Without it, each file uses its nearest config, as `horch ledger complexity` does. The lane does not set thresholds.

## Output

`{"lane": "C", "candidates": [...]}`, sorted by path, start line, function and metric. Ids are `C-001` and on. Each candidate has type `complex`. `evidence` holds `metric`, `value`, `threshold` and `severity`. `reading` is the metric id. `proposed_outcome` is the first strategy for the metric in `complexity-metrics.md`.

## Exit codes

- 0: the output is written.
- 1: the analyser failed, or it reported an unknown metric. Stderr has 1 line.
- 2: a usage error, a file outside the git root, or no git root.
- 3: `node` or the analyser folder is absent. `doctor` names what is absent. When all is present, it prints `ok: <node> <cli>` and exits 0.

## Lane rules

These rules come from `improve-code-quality`.

- Run `analyze` at least 2 times: before the edit and after it, also when the first run finds 0.
- Do at most 3 cycles.
- `severity: error` blocks and starts the next cycle. `warn` is reported, not fixed.
- Never edit a file without a new analysis after the edit.
- A function that cycle 2 flags and cycle 1 did not flag is a regression of the fix. Reconsider the fix.
- In cycle 3, the same function and metric within 10% of cycle 1 means that the fix was not enough. Try the next strategy of the metric.

## Judge

Read the strategies of the metric in `complexity-metrics.md`. For a Rust shape, read the `complexity-sweep` skill. A complexity finding inside a function that lane S proposed to split or merge is decided with that lane S candidate first.

## Limits

- `end_line` is always `null`. The analyser reports only the start line of a function.
- A file with no supported grammar gives 0 candidates, not an error.
