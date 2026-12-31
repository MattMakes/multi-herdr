# Artifact review loops advance in the completion transaction

A review ticket with the field `Loop` ends its report with a line
`Verdict: accept` or `Verdict: changes`. When the verdict asks for changes,
horch queues a fix task and a new review task, and each task that waited for
the review also waits for the new one. This happens in the transaction that
marks the review `done`. If it ran after that transaction, the watchdog could
start a later phase on work that the review refused.

The loop stops at the `max` of the field, or when a round does not have fewer
open findings than the round before it. The waiting tasks then go on a gate that
asks the operator to continue. This gate has no default answer. When no waiting
task can take the question, horch queues the fix on that gate. Without this the
question would be lost and refused work would go on: the run would settle and
open its pull request.

## Consequences

- The report is read before the transaction, because it can need `git show`
  ([ADR 0288](0288-git-runs-outside-the-write-transaction-of-the-ledger.md)).
- `horch ledger done` refuses a report with no verdict, or with a verdict that
  disagrees with its open findings.
- The fix task owns the files of all fix phases. For a fan-out phase these are
  the files of its expanded tickets. It also owns each file that the tasks of
  these phases changed ([ADR 0309](0309-the-claim-tells-a-worker-of-a-phase-not-to-wait-between-2-gates.md)).
- When the fix waits at that gate, the claim of the next review also shows the
  question and the answer. The operator can accept a result there, and the
  review writes the verdict.
- The number of findings of the round before comes from the copy of its report
  in the evidence folder. If that copy is missing, only the round limit stops
  the loop.
- A task that is already on an operator hold keeps that hold, and also waits for
  the next review. A task with its own gate keeps its question in the text of
  the new gate, and loses its default answer.
- `done --unlanded` does not advance a loop.
- A task in a shared worktree becomes `done` in the group close, not in this
  transaction. So `add-map` gives each ticket with a `Loop` its own worktree.
