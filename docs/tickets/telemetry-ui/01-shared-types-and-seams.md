# 01: Add the shared fields, dimensions, types and test seams

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Skills:** `tdd`, `codebase-design`
**Own:** `crates/horch-core/src/execution/`, `crates/horch-core/src/telemetry/mod.rs`, `crates/horch-core/src/telemetry/store.rs`, `crates/horch-core/src/telemetry/collect.rs`, `crates/horch-core/src/telemetry/invocations.rs`, `crates/horch-core/src/routing/mod.rs`, `crates/horch-core/src/routing/quota_override.rs`, `crates/horch-core/src/runtime/context.rs`, `crates/horch-core/tests/execution_store.rs`, `crates/horch-core/tests/r_execution_store.rs`, `crates/horch-core/tests/telemetry_executions.rs`, `crates/horch-core/tests/telemetry_collect.rs`, `crates/horch-core/tests/r_telemetry_core_collect.rs`, `crates/horch/src/cmd/telemetry/screen.rs`, `crates/horch/src/cmd/telemetry/mod.rs`, `crates/horch/src/cmd/telemetry/view.rs`, `crates/horch-e2e/src/harness.rs`
**Do not touch:** `crates/horch/src/cmd/spawn.rs`, `crates/horch/src/cmd/recipes.rs`, `crates/horch-core/src/routing/quota.rs`

Spec: `docs/specs/telemetry-ui.md` (sections 3.1, 3.2, 3.3 schemas, 3.5, 5.1, 9.1).

## Goal

The shared structs, the interned row dimensions and the test seams exist, so
tickets 03, 04 and 05 can run at the same time with no shared file.

## Steps

1. Section 3.5. Add `run` to `LedgerRecordV1`, to the typed `Execution` and to
   `Event`. `store::to_execution` and `store::from_execution` must keep the
   value (ADR 0048). Follow ADR 0048: add `run` after the existing optional
   keys and skip it when `None`, so an old record stays byte-identical.
2. Select `r.slug` in `ledger_workers`. Set `run` in `synthesized_record`, and
   fill it in `overlay_record`, when the worker row has a run. Set `Event.run`
   in `collect::event_for`.
3. Add `run` to `LiveRow` with `#[serde(default, skip_serializing_if = ...)]`.
   The golden fixtures `crates/horch/tests/golden/*.json` must still parse
   without an edit.
4. Section 5.1. Expand `Row` to `record` plus `dims: [u32; 12]` in the order of
   the spec. Do not change `Kept`. Give `Row` a named accessor for each
   dimension, and change each reader of `groups` (`collect.rs` `RollupFold`,
   `fold_events`, `project_rollups`) to it. `GROUPS` and the rollup output stay
   as they are.
5. Make `private_options` in `store.rs` `pub(crate)`.
6. Create `telemetry/invocations.rs` with the types of section 3.1 only:
   `Invocation`, `InvocationOutcome`, `InvocationMode`, `InvokedBy`,
   `BackfillMeta`, `INVOCATION_RETENTION_DAYS`. Export the module.
7. Create `routing/quota_override.rs` with the types of sections 3.2 and 3.3
   only: `QuotaOverrides`, `WindowOverride`, `StateOverride`, `OverrideHold`,
   `QuotaHistoryEntry`, `QUOTA_HISTORY_RETENTION_DAYS`. Export the module.
   Test a serde round trip of each JSON example in the spec for both files.
8. Add 3 fields to `Settings` in `runtime/context.rs`: `telemetry_port`
   (`HORCH_TELEMETRY_PORT`), `browser_bin` (`HORCH_BROWSER_BIN`) and
   `invoked_by` (`HORCH_INVOKED_BY`). The binary reads its environment only in
   bootstrap (ADR 0157, tests `arc_05` and `arc_06`), so every later ticket
   reads these fields and never `std::env`.
9. Set `HORCH_TELEMETRY_PORT=0` in the base environment of the e2e harness
   (`crates/horch-e2e/src/harness.rs`). No e2e test may bind 4690 to 4699.
   A herdr pane does not inherit that environment, so make
   `telemetry::collector_command` pass `HORCH_TELEMETRY_PORT` when the setting
   is present.
10. Code in this repository has no comments (ADR 0004).

## Done when

- A record and an event without `run` read and write byte-identical to before.
- A worker of a run has `run` in its record, its events and its live row.
- `nfr_02_the_store_keeps_little_per_event` passes at 320 B or less.
- `cargo build --workspace --bins`, `cargo test --workspace --locked` and
  `cargo clippy --workspace --bins --release --locked -- -D warnings` pass.
