# Decision log

Write 1 log for each run of the skill, for all lanes. Put it in `$WORK/decisions.md`, or where the ticket says.

## Template

```markdown
# humanize-code decisions: `<target file>`

- Lanes: <A, S, C, in run order>
- Scope: `<dir>`, ...
- Before: `$WORK/before.rs`, base commit `<sha>`
- Reports: `$WORK/report.md` (before the edit), `$WORK/report-after.md` (after the edit)
- History: <commits read> commits of the target file; cut by --max-commits: <yes or no>; weak: <yes or no>
- Build: `<command>`: <pass or fail>
- Tests: `<command>`: <pass or fail>
- Tests unchanged: `HC verify_tests_unchanged`: <pass or fail>

## Candidates

| lane | id | type | reading | outcome | refactoring | reason | evidence |
|---|---|---|---|---|---|---|---|
| <A, S or C> | <id> | <type> | <reading> | <outcome> | <name, or -> | <1 sentence> | <ids> |

## Lane A interfaces

1 entry for each lane A candidate with an edit outcome: the smallest interface, the interface for the most common caller, what each hides, and the choice with its reason.

## Guard

| lane | metric | scope | before | after | worse | decision |
|---|---|---|---|---|---|---|
| <A, S or C> | <metric> | <file, diff or function> | <n> | <n> | <yes or no> | <keep: why, or undone> |
```

## Columns

- `lane`: `A` (depth), `S` (shape) or `C` (complexity).
- `id`: the `id` of the candidate in the lane output, for example `A-002`, `S-004` or `C-013`.
- `type`: the candidate type of the lane, for example `cluster`, `unify` or `complex`.
- `reading`: the reading of the candidate, for example `battery-duck` or `cognitiveComplexity`.
- `outcome`: exactly 1 of `extract fully`, `extract core`, `split`, `deepen`, `simplify`, `leave`, `flag for human`.
- `refactoring`: the name of the refactoring, for example `Extract Function` or `Replace Flag Argument with Explicit Functions`. Write `-` for `leave` and `flag for human`.
- `reason`: 1 sentence. When the outcome differs from the proposed outcome, say why.
- `evidence`: the ids that decided it, for example `M2 H2 H4`, `A4` or the metric id. Cite at least 1.

## Rules

- 1 row for each candidate of each lane output. A `young-twin` pair that the report folds into a family also gets a row. Its reason can name the family.
- `leave` and `flag for human` are good outcomes. Write the reason as a fact of the code or the history, not as a lack of time.
- The guard table lists each lane S guard row whose direction is not `same`, the lane A rows that went up, and each lane C error that is still there. Each worse row has a decision.
