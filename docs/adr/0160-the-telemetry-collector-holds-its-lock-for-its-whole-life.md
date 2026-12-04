# The telemetry collector holds its lock for its whole life

The telemetry collector is the process that holds the collector lock
(`lock::CollectorLock`) from start to exit. In
`crates/horch/src/cmd/telemetry/collector.rs` the `Running` struct owns
the lock in a never-read `_lock` field for as long as it lives. Its `Drop`
releases the lock, so the field must stay named (not `_`) and owned by
`Running`.

## Consequences

- `telemetry::space` takes the lock, builds `Running` and runs the ticks
  on the main thread (`status::run_ticks`) until SIGHUP, SIGINT or SIGTERM
  sets the signal flag. `Running` is then dropped: its `Drop` closes the
  wake, which ends each SSE stream; then its fields drop in order, so the
  server stops its threads and removes `server.json`, and the lock is
  released last. The lock is free before the command exits, and another
  process can take over as collector.
- When the lock is held, `horch telemetry` prints the live collector and
  its URL and exits 0. No second process reads the store while a
  collector runs.
- A herdr pane does not inherit the environment of the horch process that
  opens it. `telemetry::collector_command` passes settings such as the
  state directory as explicit arguments (`--state-dir`).
- A snapshot's `generated_at` on disk is the time of its last content
  change, not of its last tick: the collector keeps the old stamp when
  only the time changed.
