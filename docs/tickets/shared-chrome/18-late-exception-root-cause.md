# 18: Find the cause of the `a_late_exception` failure in shared mode

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** yes
**Kind:** quality
**Review:** light
**Check:** `cargo test -p ui-prop-tester --test browser_context --test browser_endpoint --test browser_semaphore`
**Own:** `crates/ui-prop-tester/src/browser/mod.rs`, `crates/ui-prop-tester/src/browser/reflex.rs`, `crates/ui-prop-tester/src/browser/tracker.rs`, `crates/ui-prop-tester/tests/browser_settle.rs`
**Do not touch:** `crates/ui-prop-tester/tests/browser_driver.rs`, `crates/ui-prop-tester/tests/support/mod.rs`

## Goal

A test must not fail at random. Find the cause of 1 random failure, fix it in the product code,
and prove the fix with a test that starts no Chrome.

## Facts

- Test `a_late_exception_appears_in_a_following_state`
  (`crates/ui-prop-tester/tests/browser_driver.rs:1267`) failed 1 time in the full suite when
  `support::config` had `own_chrome: false` (shared mode). It passed 3 of 3 alone.
- 2 workers report that `settle` (`crates/ui-prop-tester/src/browser/mod.rs:457`) can return before
  the page is ready. This is a suspect, not a proven cause.
- In shared mode each driver works in its own browser context of 1 Chrome, with at most 4 open
  contexts for each process.
- `crates/ui-prop-tester/tests/browser_context.rs` shows how to test the driver against a fake
  debugging server with no Chrome.

## Steps

1. Reproduce with a real Chrome. Build `horch` with `cargo build --bin horch`. Set
   `HORCH_STATE_DIR` to a new temporary folder and get an address with
   `target/debug/horch browser endpoint`. Set `HORCH_BROWSER_ENDPOINT` to it. In your worktree only,
   set `own_chrome: false` in `tests/support/mod.rs` and run
   `UI_PROP_TESTER_BROWSER_TESTS=1 cargo test -p ui-prop-tester --test browser_driver`. Run 1 copy
   at a time. Record each failure. Then run `git checkout crates/ui-prop-tester/tests/support/mod.rs`:
   do not commit that edit.
2. Find the cause from the code and the CDP messages. State which event the driver waits for, and
   which event it must wait for. Do not accept "load" as a cause without the sequence of messages
   that shows it.
3. Write a failing test in `crates/ui-prop-tester/tests/browser_settle.rs` with the fake debugging
   server. The test gives the driver the message sequence of the failure.
4. Fix the cause in the product code. Wait for a condition with a deadline. Add no fixed sleep and
   no retry of a whole action.
5. Repeat step 1 with the fix: 5 runs in sequence. Record the count of failures of each test. Then
   restore `tests/support/mod.rs` again and stop the Chrome with `target/debug/horch browser stop`.
6. If another test fails at random in step 5, report it with its cause or with the evidence you
   have. Do not hide it.
7. Commit. Run `horch ledger finish`.

## Out of scope

- Do not commit a change to `tests/browser_driver.rs` or `tests/support/mod.rs`. Pull request 474
  rewrites both.
- Do not change `crates/horch-core` or `crates/horch`.
- Do not mark a test `#[ignore]`. Add no code comments.

## Done when

- The done report states the cause with the message sequence, the fix, and the failure counts of
  the 5 runs of step 5.
- `browser_settle` fails before the fix and passes after it.
- The check passes.
