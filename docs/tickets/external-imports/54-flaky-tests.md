# 54: Root-cause 3 tests that fail under load

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `codex-sol` · **Parallel:** yes
**Kind:** bugfix
**Review:** light
**Check:** `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py`
**Own:** `crates/ui-prop-tester/`

## Goal

3 tests that failed in full Check runs of this run for reasons outside the change under test pass each time, because their cause is fixed, not because a limit is longer or a test is ignored.

## Context

- Evidence from 4 workers of this run (2026-11-30), on a host with 1-minute load 26 to 77 and other fleets in work:
  1. `ui-prop-tester` `browser_driver` test `test_external_with_create_target_opens_and_closes_its_own_page`: failed 1 time in T-23 and in 3 of 4 full Check runs of T-50. It passes 4 of 4 when the `browser_driver` suite runs alone. Reported cause, not proved: it reads the Chrome page list directly after the close.
  2. `ui-prop-tester` `safety::links_that_open_new_windows_from_script_are_closed`: failed 1 time in T-24, "Chrome did not start". Passed 3 of 3 reruns.
  3. `horch-core` `messaging` test `a_served_socket_refuses_an_oversize_line_and_runs_nothing`: failed 1 time in T-50 with a broken pipe in the test client at load 68. Tickets 50 and 51 own `crates/horch-core/src/messaging/`; for this test write the cause and the fix in the DONE summary, and change the test only if T-50 is landed (`horch ledger status`) and the change is in the test client code only.
- These tests block the land step of other tasks and the whole-run gate.

## Steps

1. Reproduce each failure. Run the test in a loop while the full Check or `cargo test --workspace` runs beside it. Check: you have a failing run with its output for each test, or a statement that you could not reproduce it in N runs.
2. Find the cause of each from the code and the output. For 1: is the close awaited to completion (a target-destroyed event or an empty poll with a deadline), or does the test read a list that Chrome updates later? For 2: what decides "did not start" (port, time limit, profile folder, a second Chrome that takes the same debugging port or user data folder)? Check that parallel tests do not share a port or a profile folder.
3. Fix the cause in the product code if the product has the race (a caller of the driver has the same problem as the test). Fix the test only if only the test is wrong. A wait must be on an event or a condition with a deadline, not a sleep.
4. Prove each fix: 20 runs of the test beside a full `cargo test --workspace`, 20 of 20 pass. Record the counts.
5. Run the Check line.

## Constraints

- Do not mark a test ignored. Do not only raise a time limit; if a limit must change, state the measured times that justify it.
- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits. Write no code comments.
- Stop a Chrome or test process only by a PID that you started.

## Done when

- The Check passes.
- The DONE summary gives, for each of the 3 tests: the proved cause, the fix, and the pass count of step 4.

## Report

Run `horch ledger finish`, then `horch ledger done`.
