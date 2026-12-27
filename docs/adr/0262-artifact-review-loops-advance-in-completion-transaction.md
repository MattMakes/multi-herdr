# Artifact review loops advance in the completion transaction

A review ticket with the field `Loop` ends its report with a line
`Verdict: accept` or `Verdict: changes`. When the verdict asks for changes,
horch queues a fix task and a new review task, and each task that waited for
the review also waits for the new review. This happens in
`finish::complete_with_outputs`, in the transaction that marks the review
`done`. If it ran after that transaction, the watchdog could start a later
phase on work that the review refused.

The report is read before the transaction, because it can need `git show`
([ADR 0264](0264-git-runs-outside-the-write-transaction-of-the-ledger.md)).
`horch ledger done` refuses a report with no verdict, with `not-run`, or with a
verdict that disagrees with its open findings (lines that start with `- [ ]`).

The loop stops at the `max` of the field, or when a round does not have fewer
open findings than the round before it. Then the waiting tasks go on the hold
`gate: Phase <id> still asks for changes after <n> rounds. Continue?`. This gate
has no default answer. When no task waits for the review, horch queues the fix
and the next review, with the fix on that hold. Without it the run would settle
and its pull request would open on refused work.

The fix task has the teammate, the skills and the check of the first fix phase
that has a task in the run, and it owns the files of all fix phases. For a
fan-out phase these are the files of its expanded tickets.

## Consequences

- `task_loops` holds the round. The number of findings of the earlier round
  comes from the copy of its report in the evidence folder,
  `<task id>/review-report.md`. If that copy is missing, only the round limit
  stops the loop.
- A task that is already on an operator hold keeps that hold. A task with its
  own gate keeps its question in the text of the new gate, and loses its default
  answer.
- `done --unlanded` does not advance a loop.
- A task in a shared worktree becomes `done` in the group close, not in this
  transaction. `add-map` therefore gives each ticket with a `Loop` its own
  worktree, and prints which ones.
