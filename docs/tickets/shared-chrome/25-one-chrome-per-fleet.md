# 25: One shared Chrome for each fleet, not 1 for the machine

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus-hardening` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `cargo test -p horch-core --test browser_endpoint --test browser_guard && cargo test -p horch --test browser_cli --test browser_exclusive --test browser_mcp && cargo test -p horch-core --test arch_scan && cargo fmt --all --check`
**Own:** `crates/horch-core/src/browser/`, `crates/horch-core/src/runtime/context.rs`, `crates/horch-core/src/taskledger/watchdog.rs`, `crates/horch/src/cmd/browser.rs`, `crates/horch/src/cmd/taskledger_watch.rs`, `crates/horch-core/tests/`, `crates/horch/tests/`

## Goal

Each orchestrated fleet gets its own shared headless Chrome. 2 fleets on 1 machine must not share
1 Chrome, and the browser contexts, idle time and `stop` of 1 fleet must not touch the other.

## Facts

- `BrowserPaths::new(state_root)` in `crates/horch-core/src/browser/mod.rs` puts all state in
  `<state root>/browser/` (profile, locks, `state.json`, `activity`, logs).
- A fleet is 1 horch workspace. Its panes have `HORCH_WORKSPACE_ID`. `runtime/context.rs` reads it
  into `ctx.herdr.workspace`.
- `exclusive.lock` stops 2 dedicated Chromes at once on the machine. Keep it machine-wide.

## Steps

1. Put the state of each fleet in `<state root>/browser/fleets/<workspace id>/`. A caller with no
   workspace id uses `<state root>/browser/local/`. Keep `exclusive.lock` at
   `<state root>/browser/exclusive.lock`.
2. Verify that each caller sees the same workspace id: a worker pane, the `horch browser mcp`
   process that the Claude harness starts for a worker, a skill script that a worker runs, and
   `ui-prop-tester` run by a worker. Where a caller does not get `HORCH_WORKSPACE_ID`, pass it.
   Record the evidence for each caller in the done report.
3. `endpoint`, `status`, `stop`, `supervise` and `mcp` act on the instance of the caller's fleet.
   Add `horch browser status --all` and `horch browser stop --all` for every instance. The
   supervisor of each instance stops only its own Chrome.
4. The guard: do not count a live shared instance of any fleet. Count the other fleet Chrome main
   processes, including `chrome-headless-shell`. Keep the limit `HORCH_BROWSER_GUARD_LIMIT`.
5. Write the tests first: 2 workspace ids get 2 profiles and 2 endpoints; `stop` of 1 leaves the
   other; `--all`; no workspace id uses `local/`; the guard does not count 2 live shared
   instances.
6. Run the Check, `cargo clippy --workspace --bins --release -- -D warnings`, and
   `horch ledger complexity`. Copy this ticket file from
   `/Users/matthewscott/repo/multi-herdr/docs/tickets/shared-chrome/25-one-chrome-per-fleet.md`
   into the same folder of your worktree and commit it unchanged.
7. Commit. Run `horch ledger finish` in the foreground.

## Out of scope

- The binary (ticket 24). Docs and CHANGELOG (ticket 27). Add no code comments.

## Done when

- The Check passes. The done report gives the workspace-id evidence of step 2.
