# 04: Set and clear quota overrides from the CLI and the spawn gate

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** full
**Skills:** `tdd`, `rust-error-handling`
**Own:** `crates/horch-core/src/routing/quota_override.rs`, `crates/horch-core/src/routing/quota.rs`, `crates/horch-core/src/routing/snapshot.rs`, `crates/horch-core/src/routing/decision.rs`, `crates/horch-core/tests/r_routing_assess.rs`, `crates/horch-core/tests/r_telemetry_core_collect.rs`, `crates/horch-core/tests/quota_override.rs`, `crates/horch/src/cmd/quotacmd.rs`, `crates/horch/src/cmd/route.rs`, `crates/horch/src/cmd/telemetry/mod.rs`, `crates/horch/src/main.rs`, `crates/horch/tests/quota_override_cli.rs`
**Do not touch:** `crates/horch-core/src/telemetry/`

Spec: `docs/specs/telemetry-ui.md` (sections 3.2, 3.3, 4.3 quota rows, 9.2
item 2).

## Goal

`horch quota set` and `horch quota clear` change the pool state that
`horch quota`, `horch route` and the spawn gate all see, through 1 pure merge
function.

## Steps

1. Add the override fields to `Window` and `PoolReading` in `quota.rs`, each
   with a serde default and skipped when empty. Change the full `Window`
   literals in the 2 test files that you own.
2. Write table tests for `merge_overrides`, then the function. Cover all rules
   of section 3.3, with the clock passed in.
3. Put the forced-state check first in `QuotaView::assess_reading`.
4. Call the merge in `snapshot::obtain` on both paths, also when
   `HORCH_QUOTA_FILE` is set. `quota.json` holds only measured readings: a
   probe write must never store a merged value.
5. Write load and save of `quota-overrides.json`, and the append and month-file
   read of `quota-history-YYYY-MM.jsonl`. Pruning and the probe-change lines
   are ticket 09.
6. Put every input check (pool, window syntax, used fraction, hold, state,
   reset time, note length) in `quota_override.rs` as 1 typed function. Ticket
   11 uses the same function for `POST /api/quota/override`.
7. Add the `set` and `clear` subcommands to `horch quota` in `main.rs` and
   `quotacmd.rs`. `horch quota --json --refresh` keeps its flags.
8. Show `(manual)` in `pool_table` (`crates/horch/src/cmd/telemetry/mod.rs`),
   in `decision::summary` and in `horch route`. The TUI golden files must not
   change when no override exists.

## Done when

- A CLI test with the real binary and a fixed `HORCH_QUOTA_FILE` shows:
  `quota set claude --state exhausted` changes `horch route opus` to
  `SUBSTITUTED:` or `REFUSED:`, and `quota clear claude` restores `SPAWN:`.
- Each set, force and clear appends 1 `source: "manual"` line per affected
  window or state.
- `cargo test --workspace --locked` and
  `cargo clippy --workspace --bins --release --locked -- -D warnings` pass.
