# Decision log

Write 1 log for each run of the skill. Put it in `$WORK/decisions.md`, or where the ticket says.

## Template

```markdown
# humanize-code decisions: `<target file>`

- Scope: `<dir>`, ...
- Before: `$WORK/before.rs`
- Reports: `$WORK/report.md` (before the edit), `$WORK/report-after.md` (after the edit, when you ran it)
- History: <commits read> commits of the target file; cut by --max-commits: <yes or no>
- Build: `<command>`: <pass or fail>
- Tests: `<command>`: <pass or fail>

## Candidates

| id | type | reading | outcome | refactoring | reason | evidence |
|---|---|---|---|---|---|---|
| <candidate id> | <type> | <reading> | <outcome> | <refactoring name, or -> | <1 sentence> | <ids> |

## Guard

| metric | scope | before | after | direction | decision |
|---|---|---|---|---|---|
| <metric> | <file or function> | <n> | <n> | <changed or worse> | <keep: why, or undone> |
```

## Columns

- `id`: the `id` of the candidate in `sweep2.json`, for example `unify:src/a.rs::load|src/b.rs::read`.
- `type`: `unify`, `split`, `flag`, `entangled`, `pass_through` or `hidden_partner`.
- `reading`: the reading of sweep 2, for example `battery-duck`.
- `outcome`: exactly 1 of `extract fully`, `extract core`, `split`, `leave`, `flag for human`.
- `refactoring`: the name of the refactoring, for example `Extract Function` or `Replace Flag Argument with Explicit Functions`. Write `-` for `leave` and `flag for human`.
- `reason`: 1 sentence. Say why this outcome and not the proposed outcome, when they differ.
- `evidence`: the ids that decided it, for example `M2 H2 H4`. Cite at least 1.

## Rules

- 1 row for each candidate of `sweep2.json`. A `young-twin` pair that the report folds into a family also gets a row. Its reason can name the family.
- `leave` and `flag for human` are good outcomes. Write the reason as a fact of the code or the history, not as a lack of time.
- The guard table lists each row whose direction is not `same`. Each `worse` row has a decision.
