# 03: Record every launch attempt of horch spawn and horch fleet

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** full
**Skills:** `tdd`, `rust-error-handling`
**Own:** `crates/horch-core/src/telemetry/invocations.rs`, `crates/horch/src/cmd/spawn.rs`, `crates/horch/src/cmd/recipes.rs`, `crates/horch/src/cmd/taskledger_spawn.rs`
**Do not touch:** `crates/horch-core/src/telemetry/collect.rs`, `crates/horch/src/main.rs`

Spec: `docs/specs/telemetry-ui.md` (section 3.1 up to "Retention", section 9.2
item 1).

## Goal

Each launch attempt appends exactly 1 JSON line to
`<state_root>/telemetry/invocations-YYYY-MM.jsonl`, with 1 of the 4 outcomes.
No AI call is in the recording path.

## Steps

1. Write the append function in `invocations.rs`: mode `0600`, 1 `write_all` of
   1 line under 4096 bytes, with the truncation rules of the spec. Test 2
   threads that append at the same time.
2. Wrap `spawn()` in `spawn.rs` so that every return path after argument
   validation records 1 row. Map each refusal and failure listed in the spec.
   `refuse_over_plan` and `refusal_on_hc` use plain errors today: give them a
   typed error, because `arc_22_no_error_string_matching` forbids a match on
   error text.
3. Resolve `by` from `ctx.settings.invoked_by`, then `caller(ctx)`, then
   `operator`. Read no environment in a command (ADR 0157).
4. `CliSpawn::spawn` sets `HORCH_INVOKED_BY=horch` on its child process.
   `start_worktree_steward` calls `spawn::spawn` in this process, so it sets
   `settings.invoked_by` on its own copy of the context. `set_var` is forbidden
   (test `arc_06`).
5. Record the orchestrator start and respawn in `fleet_with()` as the spec
   states, including the immediate pane-exit error.
6. Set `Record.run` in the spawn path when the worker joins a run, and set
   `task` from `HORCH_CLAIM_TARGET` or `--replaces` when it is known.
7. A failed append prints 1 warning on stderr and never fails the launch.
8. Never record the task text, a prompt or a secret (TEL-11). Never read
   `ANTHROPIC_API_KEY`.

## Done when

- Unit tests cover each outcome, each `by`, each `mode`, each flag, the line
  size bound and the failed append.
- `cargo test --workspace --locked` and
  `cargo clippy --workspace --bins --release --locked -- -D warnings` pass.
