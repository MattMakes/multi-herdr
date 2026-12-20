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

`{"lane": "C", "candidates": [...]}`, sorted by path, start line, function and metric. Ids are `C-001` and on. Each candidate has type `complex`. `evidence` holds `metric`, `value`, `threshold`, `severity` and `size`. `size` is `{"lines", "rank", "of"}`: the line count of the function, its rank by lines among the non-test functions of the file (1 is the largest), and their count. It is `null` when the file has no language adapter (only Rust has one) or no function of that name holds the line. `reading` is the metric id. `proposed_outcome` is the first strategy for the metric in `complexity-metrics.md`.

## Exit codes

- 0: the output is written.
- 1: the analyser failed, or it reported an unknown metric. Stderr has 1 line.
- 2: a usage error, a file outside the git root, or no git root.
- 3: `node` or the analyser folder is absent. `doctor` names what is absent. When all is present, it prints `ok: <node> <cli>` and exits 0.

## Lane rules

A threshold is a reason to look, not a target. The cycle rules come from `improve-code-quality`.

- Run `analyze` at least 2 times: before the edit and after it, also when the first run finds 0.
- An `error` finding opens a cycle. The cycle ends with a fix, or with a "leave" row in the decision log that states a fact of the code. `warn` is reported, not fixed.
- A fact of the code is something a reader can check in the code, for example "1 match over 9 variants of 1 enum, 1 arm each". "The number is close to the threshold" is not a fact of the code.
- Never extract a helper only to bring a number under its threshold. The research names mechanical splitting as the expected way an agent games a complexity metric (inference, `references/sources.md`). The new helper shows up as more arguments, more call depth and more single-caller helpers, and the reader must read it with its caller.
- Run `HC guard` after each lane C edit, also when lane S is not chosen. A worse guard row is a question: keep the change and write why in the decision log, or undo it.
- Do at most 3 cycles.
- Never edit a file without a new analysis after the edit.
- A function that cycle 2 flags and cycle 1 did not flag is a regression of the fix. Reconsider the fix.
- In cycle 3, the same function and metric within 10% of cycle 1 means that the fix was not enough. Try the next strategy of the metric, or end the cycle with a "leave" row. The 10% limit is unsourced.

## Judge

Read each value beside the size of the function and its rank in the file. The output and the report show them on the same line. Never use the threshold as a verdict alone.

Read the strategies of the metric in `complexity-metrics.md`. For a Rust shape, read the `complexity-sweep` skill. A complexity finding inside a function that lane S proposed to split or merge is decided with that lane S candidate first.

## Conflict with a blocking gate

A repository can enforce the same thresholds as a blocking gate. This repository does: `horch ledger complexity` runs in the finish steps of each task, with the same analyser and the same config, and a task cannot finish while it reports a finding. This lane lets a cycle end with a "leave" row. The gate does not.

Do not change the gate. When a "leave" row and a blocking gate disagree, flag the finding for the operator with the "leave" row and its fact of the code. Do not add a helper only to pass the gate.

## Limits

- The analyser reports only the start line of a function. `end_line` comes from the Rust adapter, and is `null` when `size` is `null`.
- `HC guard` reads Rust only. For a target in another language, write in the decision log that the guard did not run.
- A file with no supported grammar gives 0 candidates, not an error.
