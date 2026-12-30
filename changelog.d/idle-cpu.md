- `horch telemetry` no longer reads every session, worker and search again
  after each write to the task ledger. On a ledger with 28,911 sessions it reads
  the rows that can still change at each tick, and the other rows at most every
  30 s.
- `horch tell` and `horch ledger finish` start no new mail courier while one
  runs for the workspace.
