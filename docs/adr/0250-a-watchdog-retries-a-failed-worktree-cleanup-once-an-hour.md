# A watchdog retries a failed worktree cleanup once an hour and records only a new reason

A watchdog retries a `cleanup_failed` worktree only when 1 hour has passed
since its own last retry. It writes a `cleanup_failed` event only when the
reason differs from the `reason` of the `worktrees` row. A cleanup that cannot
succeed, such as a branch that another worktree uses, otherwise repeats on each
pass of each watchdog: 1 branch wrote 144,952 events in 9 days.

The time of the last retry is in the memory of the watchdog process
(`LAST_RETRIES` in `taskledger/finish/cleanup.rs`). A column would need a new
schema version, and a watchdog of an older version stops when the schema is
newer. The reason is already durable, and 1 conditional `UPDATE` compares and
stores it, so 2 watchdogs do not write the same reason twice.

## Consequences

- A restarted watchdog tries again at once.
- Each watchdog counts its own hour, so a ledger with N watchdogs gets at most
  N tries an hour for 1 worktree.
- The first retry after a failed `horch ledger finish` is not delayed.
- The ledger does not show the time of the last retry. The event shows when the
  reason started.
