# A task changes its persona after 2 failed attempts

When a task loses its worker, horch queues it again. It allows 1 repeat with
the same persona. After the second failed attempt of that persona, horch moves
the task to its fallback persona, with the ends of the attempts as the reason.
When no other persona is left, horch holds the task for the orchestrator. The
limit of the run (`max_attempts`, default 3) still holds a task first.

A failed attempt is an attempt after `attempt_floor` that did not end with
`handed_off`. A handoff is planned work with a fresh context, so it does not
count.

In the ledger up to 2026-12-22, 46 of 56 tasks passed on the first repeat after
a stall, and 3 of 7 after a second stall in a row. The first number is the
reason to keep 1 repeat. The second is a small sample, so the limit of 2 is a
choice and not a measured optimum. The ticket author names the fallback, so the
move is no new choice of horch.

## Consequences

- With the default limit, a task with a fallback gets 2 attempts of its primary
  and 1 of its fallback. A task with no fallback gets 2 attempts, also when the
  run has a higher limit.
- With `--max-attempts 2` a task is held before it reaches its fallback.
- The move writes a `fallback` event with the actor `horch`. The count of failed
  launches ([ADR 0247](0247-automatic-spawning-stops-a-launch-that-keeps-failing.md))
  starts again on that event, so the new persona gets its own launch tries.
- `horch ledger requeue` starts the count again, and the task stays with the
  persona it has.
- The count does not see a changed ticket or a changed model. A ticket refresh
  between 2 attempts does not start the count again.
