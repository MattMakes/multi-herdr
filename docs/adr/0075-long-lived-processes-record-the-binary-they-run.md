# Long-lived processes record the binary they run

A detached horch process (the telemetry collector, a task-ledger watchdog)
keeps the binary that it started with, with old prices and old readers.
After `horch install` replaces that file, the process runs old code (#216).
Each such process records the identity of its executable (resolved path,
size, modification time) when it starts, and its starter compares that with
the binary that should run now (`crates/horch-core/src/exeid.rs`).

## Consequences

- `horch install` restarts each live collector or watchdog that is stale
  against the binary that it just installed. A failure only warns and names
  `horch telemetry ensure`.
- `horch install` does not start the watchdog check that other commands run
  after they finish. That check would move the watchdog back onto the old
  binary, which is the one that ran `install` (#216).
