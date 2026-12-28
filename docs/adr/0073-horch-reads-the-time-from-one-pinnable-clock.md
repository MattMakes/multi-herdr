# horch reads the time from 1 pinnable clock

Every read of the current time in horch goes through `clock::now` in
`crates/horch-core/src/clock.rs`. A test pins the time with
`HORCH_NOW=<RFC 3339>` and gets the same answer from the ledger, the
telemetry collector, the quota states and the spawn gate. A direct call to
`Utc::now` breaks that. A pinned clock is announced once on stderr, so it
cannot go unnoticed in a real run.

## Consequences

- `clock.rs` does not read `HORCH_NOW` itself. The bootstrap of the binary
  reads it into the settings and installs it once.
- `clock::stamp` writes the timestamp format of the ledger: RFC 3339 UTC
  with whole seconds and `Z`. Lexicographic order then equals chronological
  order, and ledger queries compare these strings.
- Heartbeats and the liveness checks of compaction jobs are the exception.
  They use the real wall clock, because a reader compares them with real
  file modification times and spawn times, and a pinned test clock would
  misjudge liveness.
