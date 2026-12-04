# 22: Read `HORCH_EXCLUSIVE_HELD` through the runtime context

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus-hardening` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `cargo test -p horch-core --test arch_scan && cargo test -p horch --test browser_exclusive && cargo fmt --all --check`
**Own:** `crates/horch-core/src/browser/exclusive.rs`, `crates/horch-core/src/runtime/context.rs`, `crates/horch/src/cmd/browser.rs`, `crates/horch/tests/browser_exclusive.rs`, `docs/tickets/shared-chrome/22-exclusive-env-through-runtime.md`

## Goal

The run gate (`bash scripts/phase-gate.sh`) fails on 1 test: `arc_05_no_ambient_env_in_core` in
`crates/horch-core/tests/arch_scan.rs`. Make it pass with no change to that test.

## Facts

- The failure text: `ambient environment access outside runtime/: browser/exclusive.rs:17:
  std::env::var: std::env::var_os(HELD_ENV).is_some_and(|value| value == "1")`. Task T-37 added
  that line.
- The rule: code in `crates/horch-core/src/` reads the environment only in `runtime/`.
- `crates/horch-core/src/runtime/context.rs` already reads `HORCH_BROWSER_MCP_NPX` into
  `settings.browser.mcp_npx`. Use the same pattern.

## Steps

1. Run the Check. Confirm that `arc_05_no_ambient_env_in_core` fails.
2. Read `HORCH_EXCLUSIVE_HELD` in `runtime/context.rs` into a field of the browser settings.
   Remove the environment read from `browser/exclusive.rs`. The caller gets the value from the
   runtime context.
3. Keep the behaviour of T-37: a nested call exits 2 at once; command mode sets the variable for
   its child.
4. Copy this ticket file from
   `/Users/matthewscott/repo/multi-herdr/docs/tickets/shared-chrome/22-exclusive-env-through-runtime.md`
   into the same folder of your worktree and commit it unchanged.
5. Run the Check. Run `cargo clippy --workspace --bins --release -- -D warnings`.
6. Commit. Run `horch ledger finish` in the foreground.

## Out of scope

- Do not change `crates/horch-core/tests/arch_scan.rs`. Do not add the file to a pending list.
- Add no code comments.

## Done when

- The Check passes, with the 18 tests of `browser_exclusive` unchanged in count.
