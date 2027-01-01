# A ticket says that the orchestrator or a team does it

A run can hold a step that the orchestrator does itself, and a team of several
teammates on 1 goal. Both are tasks whose stored ticket has a field:
`Orchestrator` or `Member` ([ticket-format.md](../specs/ticket-format.md)). The
ledger has no new column, no new status and no new hold.

A hold was the first design. It has to be set again after each requeue,
refresh and cancel, and each place that reads holds needs a special case. 1
missed place gives the step to a worker. Now 1 function,
`orchestrator_steps::next_action`, answers from the ticket, and the board, the
claim, the spawns, `status`, the heartbeat and the run state ask it.

A team is the placeholder of [ADR 0286](0286-fan-out-phases-expand-with-add-map-into.md)
with numbers. There is 1 way to make many tasks, for a map of the orchestrator,
a map of a teammate, and the tickets that horch makes when nobody plans.

## Consequences

- The primary persona of these tasks is the word `orchestrator`, because the
  schema needs one. No teammate has that name.
- A step of the orchestrator is no approval of the operator. `add-map` refuses
  a `Gate` on a `decide` step.
- A team that nobody plans writes reports only. Each member gets the same
  ticket, so code of 2 members would land in the same files. Code needs a map
  that gives each member its own files.
- A team that nobody plans has fixed numbers, because nobody can choose from a
  range.
- `together` does not mean at the same time. The limits of workers, load and
  pace can hold a member back until another one has ended. The notes of the
  ledger stay readable for it. A shared file would not reach a member in its
  own worktree or in a sandbox.
- `at least <n>` cancels a member only when it failed or waits for one that
  failed. A stop by a safeguard ([ADR 0281](0281-a-safeguard-stop-is-held-for-the-operator.md))
  and a hold of the operator keep the team waiting.
- The heartbeat repeats an open step every 30 minutes, and not at the growing
  intervals of a task that waits for others: only the orchestrator can end it.
