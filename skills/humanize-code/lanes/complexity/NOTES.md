# Lane C: complexity (notes for ticket 16)

## Commands

- `python3 -I lanes/complexity/complexity_lane.py analyze --file <path> [--file <path>]... --out <c.json> [--config <path>] [--analyser <dir>]`
- `python3 -I lanes/complexity/complexity_lane.py doctor [--analyser <dir>]`
- Run from inside the git work tree. Paths in the output are relative to the git root (the nearest folder above the working folder that holds `.git`).
- Analyser folder, first match wins: `--analyser <dir>`, `HUMANIZE_CODE_ANALYSER`, then `complexity-sweep/` next to `horch` on `PATH`. The lane runs `node <dir>/code/cli/dist/index.js --format json --threshold-action none`.
- Config: `--config` applies to every file. Without it, each file uses its nearest config, as `horch ledger complexity` does: walk up from the file's folder to the git root, take the first of `package.json` (only when its text holds `"static-analysis"`), `.static-analysisrc[.json|.yaml|.yml|.js|.ts|.cjs|.mjs]`, `.config/static-analysisrc[...]`, `static-analysis.config.[js|ts|cjs|mjs]`. Files group by config, 1 analyser run per group.

## Output

`{"lane": "C", "candidates": [...]}`, keys sorted, candidates sorted by path, start line, function, metric, ids `C-001` on. Each candidate: `type` `complex`, `evidence` = metric, value, threshold, severity; `reading` = metric id; `proposed_outcome` = first strategy for the metric in `references/complexity-metrics.md`.

## Exit codes

- 0: report written.
- 1: the analyser exited non-zero; stderr has its first stderr line. An unknown metric id also exits 1.
- 2: usage error, a file outside the git root, or no git root.
- 3: `node` or the analyser folder is absent; 1 stderr line names what. `doctor` prints `ok: <node> <cli>` and exits 0 otherwise.
- Every error message is 1 line on stderr that starts `complexity_lane:`.

## Lane rules (from improve-code-quality)

- Run `analyze` at least 2 times: before the edit and after it, even when the first run finds 0.
- At most 3 cycles. No "one more pass".
- `severity: error` blocks and starts another cycle. `warn` is reported, not fixed.
- Never edit a file without a new analysis after it.
- A function flagged in cycle 2 and not in cycle 1 is a regression of the fix: reconsider the fix.
- Cycle 3: same function and metric within 10% of cycle 1 means the fix was not enough; try the next strategy.

## Limits

- `end_line` is always `null`: the analyser reports only the start line of a function.
- The metric guidance is language-neutral. For Rust shapes use the bundled `complexity-sweep` skill.
- Thresholds come from the analyser defaults or the config; the lane does not set them.
- A file with no supported grammar gives 0 candidates, not an error.
