# 09: Merge overrides, log quota history and share state from the collector

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** full
**Skills:** `tdd`, `codebase-design`
**Own:** `crates/horch-core/src/telemetry/collect.rs`, `crates/horch-core/src/telemetry/store.rs`, `crates/horch-core/src/telemetry/timing.rs`, `crates/horch-core/src/routing/quota_override.rs`, `crates/horch-core/tests/telemetry_collect.rs`, `crates/horch-core/tests/r_telemetry_core_collect.rs`, `crates/horch-core/tests/telemetry_shared.rs`

Spec: `docs/specs/telemetry-ui.md` (sections 2 diagram, 3.2 append triggers and
retention, 3.3 rule 5, 4.1, 9.2 item 2).

## Goal

The snapshot shows overridden pools, every measured quota change is in the
history file, and another thread can query the collector data without a copy
and without a stall of the tick.

## Steps

1. Apply `merge_overrides` in both branches of `update_quota` (with and without
   `HORCH_QUOTA_FILE`). Write `quota.json` from the unmerged reading.
2. In `merged_quota`, when the content of `quota.json` changes apart from
   `written_at`, append 1 history line per changed window, or 1 windowless line
   for a state change. A quiet tick appends 0 bytes. Prune history month files
   older than 400 days at startup.
3. Add `Collector::tick_with_probe(now, force_probe)`. `tick(now)` keeps its
   behavior. Add the forced variant of `Probing`.
4. Keep the last 180 `TickSample` values, with the phases of `timing.rs`.
5. Put the event `Table` behind a shared handle that a reader can lock for a
   query. Do all disk I/O before the write lock, and hold the lock only to
   append. Do not clone the table: `nfr_02_live_store_rss` bounds the memory.
6. Define `SharedState` in `telemetry/collect.rs` with the fields of section
   4.1 that core owns: snapshot, overrides, table handle, records, invocations,
   `complete_since`, tick count, samples, last error, policy. The server fields
   belong to ticket 10.

## Done when

- A test holds a read lock on 1 thread while a tick does its disk reads, and
  the tick does not wait before its append step.
- A change of a window appends exactly 1 line, and the next quiet tick appends
  0 bytes.
- All `nfr_02_*` tests, `cargo test --workspace --locked` and
  `cargo clippy --workspace --bins --release --locked -- -D warnings` pass.
