# 20: Make a nested `horch browser run-exclusive` call fail fast

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus-hardening` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `cargo test -p horch --test browser_exclusive`
**Own:** `crates/horch-core/src/browser/exclusive.rs`, `crates/horch/src/cmd/browser.rs`, `crates/horch/tests/browser_exclusive.rs`

## Goal

A command that runs under `horch browser run-exclusive` and calls `run-exclusive` again must get
an error at once. Today the second call waits forever, because the first call holds
`exclusive.lock`.

## Facts

- `crates/horch-core/src/browser/exclusive.rs` has `acquire` and `run`. The lock is the DirLock
  `<state_root>/browser/exclusive.lock`.
- `crates/horch/src/cmd/browser.rs` has the `RunExclusive` subcommand with command mode and
  `--hold` mode.
- `skills/` scripts call `run-exclusive` at 1 level. An agent can still type
  `horch browser run-exclusive -- python3 check_page.py --preview`, which nests 2 levels.

## Steps

1. Write the failing tests first in `crates/horch/tests/browser_exclusive.rs`:
   - Command mode sets `HORCH_EXCLUSIVE_HELD=1` in the environment of its child.
   - A `run-exclusive` call (command mode or `--hold`) with `HORCH_EXCLUSIVE_HELD=1` in its
     environment exits 2 in less than 2 seconds, and does not take or wait for the lock.
   - The error text on stderr states the cause and the correction in 1 line: the caller already
     runs under `run-exclusive`; remove the inner wrapper.
2. Implement the 2 behaviours.
3. Run the Check. Run `cargo clippy --workspace --bins --release -- -D warnings`.
4. Commit. Run `horch ledger finish` in the foreground.

## Out of scope

- Do not change the lock, the poll interval or the signal behaviour.
- `--hold` mode has no child of its own. Do not add a marker protocol for it.
- Do not change `skills/`. Add no code comments.

## Done when

- The new tests fail before the change and pass after it.
- The Check passes with each earlier test of `browser_exclusive` unchanged.
