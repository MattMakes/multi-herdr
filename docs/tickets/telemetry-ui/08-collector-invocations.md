# 08: Tail, prune and backfill invocations in the collector

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch-core --locked`
**Skills:** `tdd`, `data-migrations`
**Own:** `crates/horch-core/src/telemetry/invocations.rs`, `crates/horch-core/src/telemetry/collect.rs`, `crates/horch-core/tests/telemetry_invocations.rs`

Spec: `docs/specs/telemetry-ui.md` (section 3.1 from "Retention" to "In-memory
tailing", 9.2 item 1).

## Goal

The collector holds the last 35 days of invocations in memory, deletes month
files older than 400 days, and backfills old sessions 1 time.

## Steps

1. Write the month-file reader and the byte-offset tailer. A file that shrinks
   or changes inode is read again, with rows deduplicated by `invocation_id`.
   A partial last line waits for the next tick.
2. Write the 400-day pruning. It runs at collector startup.
3. Write the backfill of the spec. Only the process that holds the collector
   lock runs it, and `invocations-backfill.json` is written last, so a crash
   before that point repeats the backfill with no duplicate `record_id`.
4. Call tail, prune and backfill from `collect.rs`. A quiet tick must read no
   unchanged file (`nfr_02_steady_tick_allocates_nothing_per_event`, ADR 0106).
5. Expose the rows and `complete_since` to the caller of `Collector`.
6. Add the on-demand read of older month files for queries beyond 35 days.

## Done when

Tests cover: append seen on the next tick, truncation, inode change, partial
line, pruning at the month edge, backfill 1 time, skip of recorded ids, and the
2 forms of `complete_since`. The Check passes.
