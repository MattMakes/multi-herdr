# 23: Remove the fixed 200 ms wait from the virtual time policy test

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-bugfix`, fallback `opus-hardening` · **Parallel:** yes
**Kind:** quality
**Review:** none
**Check:** `for i in 1 2 3 4 5; do cargo test -p ui-prop-tester --test browser_driver || exit 1; done`
**Own:** `crates/ui-prop-tester/tests/`
**Do not touch:** `crates/ui-prop-tester/src/`, `skills/`, `teammates/`

## Goal

The test `a_virtual_time_policy_is_applied_before_the_first_navigation` in `crates/ui-prop-tester/tests/browser_driver.rs` does not depend on a fixed wait time.

## Context

Task T-21 (commit 7fbf238b) fixed 4 tests of this file that raced a fixed timer against a loaded machine.
Its fix pattern: the test waits for a page condition with `wait_until`, not for a fixed time.
T-21 reported that this 1 test still waits a fixed 200 ms, and can fail the same way under load.
Read the 4 fixed tests in commit 7fbf238b first: `git show 7fbf238b -- crates/ui-prop-tester/tests/browser_driver.rs`.

## Rules

- WARNING: Run at most 1 `browser_driver` test binary at 1 time. Start no load loops. The machine is shared.
- A longer sleep, a larger timeout, a retry or `#[ignore]` is not a fix.
- Keep what the test proves: the virtual time policy is active before the first navigation.
- If the fixed wait is needed to prove that something does not happen, find a deterministic signal for it. If none exists, send `QUESTION:` to the orchestrator with the options.

## Steps

1. Read the test and find what the 200 ms wait waits for.
2. Replace the wait with a wait for the page condition, in the pattern of commit 7fbf238b.
3. Search `crates/ui-prop-tester/tests/browser_driver.rs` for other fixed waits that an assertion depends on. Fix each one the same way. List each one in the DONE message.
4. Run the Check command.

## Done when

- The Check command passes.
- The test has no fixed wait that its assertion depends on.
- The DONE message lists each wait that was changed, and each fixed wait that stays with the reason.
