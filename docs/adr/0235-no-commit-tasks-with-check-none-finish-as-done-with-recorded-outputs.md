# No-commit tasks with `--check none` finish as `done` with recorded outputs

A task that produces no commit finishes as `done`. This covers a report task
and a solo `horch ledger task --file <brief> --check none` task. Its code
finish steps are `not_applicable` when no worktree exists, or when the
worktree has no commit since the claim and no change. The task does not park
as `held: unlanded`. A ticket for planned work that is not a report still
needs a worktree.

A report can need a check and no worktree, for example when its output is in a
folder that git ignores. Its ticket says `**Worktree:** none`. horch then makes
no worktree for it, and the step `check` runs the check in the main checkout.
That step does not ask for a clean tree, because the changes there belong to
other work. The other code finish steps are `not_applicable`. horch refuses
`none` on a ticket that is not a report. A report with a check and without that
line still needs a worktree, because its check can depend on its commit.

The deliverable of such a task is a file, often under `ai_docs/` in the main
checkout. Before `cleanup` removes a zero-commit worktree, horch copies each
ignored file under `ai_docs/` of that worktree (at most 5 MiB per file) into
`<evidence folder>/<task id>/artifacts/` and records it in `run_files`.
`horch ledger done "<summary>" --output <path>` records a file that the worker
wrote outside any worktree, and it can be given more than once. Land still
refuses a worktree with a tracked change or an untracked file that git does
not ignore, and a worktree with a commit lands as usual
([ADR 0089](0089-ledger-git-calls-never-force.md)).

A worker that parks a finished report as `held: unlanded` makes the operator
decide about work that has nothing to land, and the report is lost when the
worktree is removed.

## Consequences

- The run can settle when every no-commit task is `done`.
- A report is readable through the trail and the run board after the
  worktree is gone.
- A file larger than 5 MiB is not copied to the evidence folder.
