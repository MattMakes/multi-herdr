# Operator holds and workflow gates use held_reason prefixes, not new task statuses

A task can wait for the operator in 2 new ways. `horch ledger hold T-n
"<reason>"` holds a queued or running task, and a `Gate` cell in a `MAP.md`
row makes a task wait at an operator question before it can start. Neither
gets a task status of its own. The task stays `queued` and records the reason
in `tasks.held_reason` with a prefix: `operator: <reason>` for a hold and
`gate: <question>` for a gate (`HeldReason::OPERATOR_PREFIX` and
`HeldReason::GATE_PREFIX` in `crates/horch-core/src/taskledger/model.rs`).
`Task::is_operator_hold` and `Task::gate_question` read them. ADR 0093 keeps
`held_reason` free text so that a new reason needs no table rebuild, and the
status `CHECK` list keeps its words.

## Consequences

- `horch ledger requeue T-n "<reason>"` releases both: it ends a hold and
  opens a gate. No separate release command exists.
- A held or gated task leaves the startable list, `plan-workers` and the
  heartbeat. The watchdog sends 1 `QUESTION:` wake for a gate when the
  blockers of its task are done.
- Every reader that tells a hold from a gate or from an `unlanded` park must
  use the `Task` methods, not compare the text.
