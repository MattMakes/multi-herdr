# 21: Test the invocation log and the overrides end to end

<!-- horch-ticket: 1 -->
**Persona:** primary `qa-engineer`, fallback `opus` · **Parallel:** yes
**Kind:** quality
**Review:** light
**Check:** `cargo build --workspace --bins --locked && cargo test -p horch-e2e --locked --test telemetry_ui_invocations --test telemetry_ui_overrides`
**Skills:** `tdd`
**Own:** `crates/horch-e2e/tests/telemetry_ui_invocations.rs`, `crates/horch-e2e/tests/telemetry_ui_overrides.rs`

Spec: `docs/specs/telemetry-ui.md` (section 9.1, section 9.2 items 1 and 2).

## Goal

Hermetic tests with the fake harnesses prove what `horch spawn`, `horch fleet`
and `horch quota` write to disk.

## Steps

1. Use the e2e `Harness` (`crates/horch-e2e/src/harness.rs`). Do not edit it.
2. Invocations: 1 line for each of `spawned`, `substituted`, `refused` and
   `launch_failed`; the orchestrator line of `horch fleet`; `by` for operator,
   orchestrator and horch; 2 spawns at the same time give 2 valid lines; a
   read-only telemetry directory warns and the spawn still succeeds.
3. Overrides: `quota set --state exhausted` changes the `horch route` and the
   spawn result; `quota clear` restores it; `until_probe` and `pinned` with
   `HORCH_NOW`; a window on `opencode-zen`; each action adds 1 history line.
4. Scan the state directory for the TEL-11 sentinels: 0 hits.
5. No fixed sleep and no fixed port. Never accept a flaky test: load on the
   host can be high, so wait on a condition with the harness helpers. End each
   process that you start by its pid.
6. A test that fails because of a defect in the code stays red. Send QUESTION:
   with the evidence. Do not edit code outside your Own paths.

## Done when

The Check passes 3 times in a row.
