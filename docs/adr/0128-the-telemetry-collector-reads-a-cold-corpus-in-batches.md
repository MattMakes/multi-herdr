# The telemetry collector reads a cold corpus in batches

The telemetry collector reads new events in batches and holds at most 1
batch in memory (NFR-02, L7). Until W18 a cold tick held every new event of
the corpus: 1.5 million events and 3.4 GB peak RSS on the 1 GB corpus. Each
batch is appended before its cursor is saved. A crash after a batch's
append and before its cursor save resumes with no event lost and none
stored twice. `crates/horch-core/tests/nfr.rs` checks the bound.

## Consequences

- No test bounds elapsed time, because a wall-time bound fails on a slow or
  loaded machine and passes on a fast one when the batch rule is gone. The
  ignored perf test `nfr_02_tick_budget` bounds counts: a cold tick holds at
  most 1 batch and stores more than 1 batch, and a steady tick stores no new
  event. It prints the times.

- The peak RSS check reads `ru_maxrss` from `getrusage`, which reports
  bytes on macOS and KiB on Linux. The conversion divides by a per-OS
  factor.
