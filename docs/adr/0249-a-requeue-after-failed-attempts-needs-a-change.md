# A requeue after failed attempts needs a change

A task that horch holds for failed attempts
([ADR 0248](0248-a-task-changes-its-persona-after-2-failed-attempts.md)) is
requeued only after its ticket text or its persona differs from the last
attempt. `horch ledger requeue --same "<why>"` repeats it with no change and
records why, for example after a restart of the host. Without this rule a
requeue clears the count of failed attempts, and the attempt limit repeats
without an end.

The ticket hash of the last attempt is the old hash in the first refresh note
after the claim of that attempt. This needs no new column.

## Consequences

- A refresh that ends at the same text is no change.
- A changed check or a changed model does not count. The orchestrator uses
  `--same`.
- The rule does not apply to a parked task, an operator hold, a gate hold or a
  cancelled task. A cancel and a requeue therefore go around it.
- Code reads the text of the refresh note. Its prefix is 1 constant that the
  writer and the reader share (`REFRESHED_FROM` in `taskledger/tasks/change.rs`).
