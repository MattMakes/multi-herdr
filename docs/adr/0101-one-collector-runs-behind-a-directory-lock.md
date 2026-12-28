# One collector runs behind a directory lock

`crates/horch-core/src/telemetry/lock.rs` holds the collector singleton
(SPC-01). The lock is a directory made with `create_dir`, which is atomic,
and the holder writes its info next to it. A lock whose holder is dead is
broken, and the breaker says so. Liveness is "the pid exists and has the
recorded start time", so a reused pid does not keep a stale lock alive.

`horch telemetry ensure` does not wait for the collector that it starts
(`crates/horch-core/src/telemetry/start.rs`, SPC-03): under load the new
process can take longer than any fixed wait to take the lock. It records the
start request and returns. The started process writes a marker with its pid
as its first step. A later `ensure` that finds no lock holder can then tell a
slow start from a failed one, reports a failed one and starts the collector
again.

## Consequences

- Info without a start time, or a platform without start times (Windows),
  falls back to "the pid exists".
- A lock directory without info is live while it is young: a holder sits
  between `create_dir` and writing its info for a moment. Only an old, empty
  lock is stale.
- A recorded pid that names no single process is a dead holder. Cast to a
  `pid_t` it can turn into -1, and `kill(-1)` signals every process.
- The holder records its binary (path, size and modification time). A
  collector keeps running the binary it started with, so after an install
  replaces that file it runs old code: old prices, old readers.
  `horch telemetry ensure` and `horch install` find such a collector and
  stop it, by pid and start time only, and start a current one.
- A failed start is a marker whose pid is dead, or a request with no marker
  after `UNSEEN_AFTER`. That time decides only when to retry, never whether
  `ensure` succeeds. A wrong guess costs nothing: the lock lets only 1
  collector run.
- The age of a request is the file's modification time, not `HORCH_NOW`: a
  pinned clock must not hold a start forever.
- The collector runs in its own workspace and is never focused. The process
  that takes the lock closes every other old collector workspace.
- Nothing in the handshake holds telemetry. The collector reads session
  records and transcripts from where they are, so a late start loses no
  event.
