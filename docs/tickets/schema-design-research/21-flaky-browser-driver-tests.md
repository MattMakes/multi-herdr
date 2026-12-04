# 21: Find and fix the root cause of 2 flaky browser_driver tests

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `qa-engineer` · **Parallel:** yes
**Kind:** quality
**Review:** none
**Check:** `for i in 1 2 3 4 5; do cargo test -p ui-prop-tester --test browser_driver || exit 1; done`
**Own:** `crates/ui-prop-tester/`
**Do not touch:** `skills/`, `teammates/`, `docs/research/`

## Goal

These 2 tests in `crates/ui-prop-tester/tests/browser_driver.rs` pass on each run, also when the whole workspace test suite runs at the same time:
- `actions::scrolling_reaches_the_bottom_and_returns_to_the_top` (line 642)
- `live::a_late_exception_appears_in_a_following_state` (line 1267)

## Context

Task T-18 ran `HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate`. The 2 tests failed 1 time and passed on the rerun.
Task T-18 did not change `crates/ui-prop-tester/`.
The failure output of that run is in the transcript `/Users/matthewscott/.claude/projects/-Users-matthewscott-repo-multi-herdr/84813a8c-6bf5-4514-80d5-4bcef3a7b2e8.jsonl`. Search it for the 2 test names.
During the gate, horch reported 24 to 29 Chrome main processes of `ui-prop-tester` at the same time. Its limit is 3. This can be the cause: each test starts its own Chrome, and the machine is loaded. Prove or refute it. Do not assume it.

## Rules

- This project does not accept a flaky test. A retry, a longer sleep, a larger timeout or an `#[ignore]` is not a fix.
- Find the root cause first. Show it with evidence: a reproduction, a log or a measurement.
- Fix the cause. Examples of a real fix: wait for the event the test needs instead of a fixed time; limit how many Chromes the test binary runs at 1 time; share 1 Chrome between tests.
- If a test cannot be made deterministic, test the behavior in a different, deterministic way, or delete the test and say what coverage is lost.

## Steps

1. Read the failure output of the 2 tests in the transcript.
2. Reproduce the failure. Run the test binary under load, for example at the same time as `cargo test --workspace`, or 10 times in a loop.
3. Find the root cause. Write it in a progress note.
4. Fix it in `crates/ui-prop-tester/`.
5. Check the other tests of `browser_driver.rs` for the same cause. Fix each one that has it.
6. Run the Check command. Then run `cargo test -p ui-prop-tester --test browser_driver` 1 time while `cargo test --workspace` runs.

## Out of scope

- Do not change files outside `crates/ui-prop-tester/`. If the cause is outside it, send `BLOCKED:` with the file and the evidence.
- Do not change the Chrome limit of the horch browser guard.

## Done when

- The Check command passes.
- The DONE message states the root cause, the evidence and the fix.
- The DONE message states whether the many Chrome processes were the cause.
