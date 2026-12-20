# 09: Tail and prune hook events in the collector, and show the journal status line

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch-core --test all -- telemetry_collect:: telemetry_hooks:: && cargo test -p horch --bin horch -- telemetry::`
**Skills:** `tdd`
**Own:** `crates/horch-core/src/telemetry/hooks.rs`, `crates/horch-core/src/telemetry/collect.rs`, `crates/horch-core/src/telemetry/AGENTS.md`, `crates/horch-core/tests/telemetry_collect.rs`, `crates/horch-core/tests/telemetry_hooks.rs`, `crates/horch/src/cmd/telemetry/collector.rs`, `crates/horch/src/cmd/telemetry/status.rs`

Spec: `docs/specs/work-journal.md` (Implementation Decisions 2 "Retention" and "Collector tailing", 7 "Telemetry collector status block").

## Goal

The collector keeps the last 35 days of hook events in memory, reads new lines by byte offset,
prunes old month files, wakes SSE clients on new events, and prints 1 journal line in the
`horch telemetry` status block.

## Steps

1. Write the tests first, in `telemetry_collect.rs` and `telemetry_hooks.rs`.
2. Add a byte-offset tailer of `hooks-YYYY-MM.jsonl` in `telemetry/hooks.rs`, built like
   `InvocationTail`. Keep 35 days in memory and evict older rows. Dedupe by `event_id`.
3. Prune hook and summary month files at collector start and once per UTC day (ADR 0206).
4. Notify the `Wake` hub when the tail reads new events.
5. Put the tail in the shared state of `crates/horch/src/cmd/telemetry/collector.rs`.
6. Add 1 line to the status block in `status.rs`: `in flight   <n> tasks, <m> operator`, from the
   journal query of ticket 04 for today.
7. Tests: a restart re-reads 0 duplicate events; a line written after the last tick shows on the
   next tick; events older than 35 days leave memory but stay on disk; prune at 400 days.
8. Add the tailer to `crates/horch-core/src/telemetry/AGENTS.md`.

## Done when

The Check passes. The `<= 320 B/event` token-store budget does not change.
