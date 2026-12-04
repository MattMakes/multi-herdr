# 13: Print and open the telemetry URL at fleet start

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Skills:** `tdd`
**Own:** `crates/horch/src/cmd/telemetry/mod.rs`, `crates/horch/src/main.rs`, `crates/horch/src/cmd/recipes.rs`, `crates/horch-e2e/tests/telemetry_start_handshake.rs`, `crates/horch-e2e/tests/fleet_start.rs`, `crates/horch-e2e/tests/hc_fleet_start.rs`, `teammates/_base/fleet-orchestrator.md`, `teammates/_base/fleet-worker.md`, `crates/horch-core/tests/golden_prompts.rs`
**Do not touch:** `crates/horch/src/cmd/telemetry/server.rs`, `crates/horch/src/cmd/telemetry/server/`, `crates/horch-core/tests/golden/`

Spec: `docs/specs/telemetry-ui.md` (sections 4.2, 4.3 telemetry rows, 9.2
item 5).

## Goal

`horch fleet` and `horch telemetry ensure` print
`telemetry: http://127.0.0.1:<port>/`. `horch telemetry url` and
`horch telemetry open` exist.

## Steps

1. Write `ensure` as section 4.2 states: read `server.json`, check that its pid
   and start time match the live collector, wait at most 2000 ms after a start,
   and exit 0 with the "starting" line after that. Keep SPC-03 and SPC-06.
2. Print the line from `fleet_with()` in `recipes.rs`.
3. Add `Url` and `Open` to `TelemetrySub`. `open` uses
   `ctx.settings.browser_bin` first.
4. Change the briefings. The Usage limits block of `fleet-orchestrator.md` gets
   1 line about `horch telemetry url`. Tell workers in `fleet-worker.md` that
   they do not run `horch quota set` or `horch quota clear`.
5. Add each change as a named sanctioned block in
   `crates/horch-core/tests/golden_prompts.rs`. The spec names
   `crates/horch/tests/golden_prompts.rs`, which does not exist. The files in
   `tests/golden/` are frozen old text and stay unchanged (ADR 0123, 0127).
6. Keep the test that checks the fleet output when the start fails.

## Done when

- The e2e tests show the fleet line, the "starting" line with a blocked
  collector, `url` exit codes 0 and 1, and `open` with a fake browser binary
  that gets the exact URL.
- `cargo test --workspace --locked`,
  `HORCH_TEAMMATES_DIR=teammates target/debug/horch teammates --check` (with
  `HORCH_LEDGER_DB` and `HORCH_STATE_DIR` set to scratch paths) and
  `cargo clippy --workspace --bins --release --locked -- -D warnings` pass.
