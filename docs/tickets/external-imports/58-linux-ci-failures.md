# 58: 2 broker tests fail on Linux CI

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `codex-sol` · **Parallel:** yes
**Kind:** bugfix
**Review:** light
**Check:** `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py && python3 -I skills/web-platform-guides/scripts/test_check_index.py`
**Own:** `crates/horch-core/src/harness/launch.rs`, `crates/horch-core/src/messaging/broker.rs`, `crates/horch-core/src/taskledger/git.rs`

## Goal

The CI job `test (ubuntu-latest)` of PR #467 passes, because the cause of each of its 2 failures is fixed.

## Context

- Tip `adceefdf` of `fleet/external-imports`. The local gate on macOS passes. CI job: https://github.com/MattMakes/multi-herdr/actions/runs/46496172074/job/142121550511 . Read its log with `gh run view 46496172074 --log-failed`.
- Failure 1: `harness::launch::tests::only_an_agent_with_a_broker_gets_the_broker_socket_variable` (`crates/horch-core/src/harness/launch.rs:1228`). Reported cause: the launch refuses because `bwrap` and `socat` are not on PATH on the runner. Find how other launch tests of this file stay independent of the host tools, and do the same. Do not remove the product check that a Linux sandbox needs those tools.
- Failure 2: `messaging::broker::ledger_tests::a_process_that_leaves_the_group_of_git_does_not_hold_the_request` (`crates/horch-core/src/messaging/broker.rs:1628`): the assertion `still_runs && killed.unwrap().success()` fails. Cause not known. The test came with T-50 (time bounds, stop of a git process group). It is possible that the product has a Linux defect (process groups, signals, reaping, `setsid`), and not only the test.
- `cargo test` stops after the first failing target, so the later test targets did not run on Ubuntu. More Linux failures can exist.
- This host is macOS. Docker is available: you can run the tests in a Linux container (`rust` image, the repository mounted read-only and copied inside, or a `git archive` of your worktree). Do not install a tool on the host.

## Steps

1. Reproduce both failures on Linux in a container. Then run `cargo test --workspace --no-fail-fast` there to find each other Linux failure. Check: you have the list of failing tests on Linux with output.
2. Find the cause of each. For failure 2 state if the product or the test is wrong, with evidence.
3. Fix each cause, test first where the product is wrong. A wait is on a condition with a deadline, not a sleep. Do not mark a test ignored and do not gate a test to macOS only unless the feature under test does not exist on Linux; state each such gate and its reason.
4. Run the full workspace tests in the container again. Check: 0 failures, or only failures that also fail on `origin/main` in the same container (list them; do not fix them).
5. Run the Check line on the host. Run `horch ledger finish`.
6. After the land, wait for CI: `gh pr checks 467 --watch`. If `test (ubuntu-latest)` fails again, read the log, fix, and land again in this task (run `horch ledger finish` again after a new commit; if finish refuses, send `horch tell orchestrator "BLOCKED: ..."`).

## Constraints

- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits. Write no code comments.
- Stop a container or process only if you started it. Remove your containers and images of this task at the end, except a base image that was on the host before.
- The browser tests of `ui-prop-tester` need Chrome; if they cannot run in the container, state that and exclude only them from step 1.

## Done when

- `gh pr checks 467` shows `test (ubuntu-latest)` pass on the new tip.
- The DONE summary gives the cause and fix of each failure, the Linux failure list of step 1, and the final CI result.

## Report

Run `horch ledger done` after CI is green.
