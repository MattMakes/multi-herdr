# Issue triage 17: vcs-network

Run branch base: `ca11987e`.

## #408 VALID

Evidence: `crates/horch-core/src/vcs/network.rs:23-29` defines `FIXED_ENV`, `FORBIDDEN_ENV` and `FIXED_CONFIG`. `crates/horch-marketplace/src/git.rs:7`, `:49` and `:55` define the same 3 lists, and `GitRunner::output` applies them at `crates/horch-marketplace/src/git.rs:170-182`. The values are equal today, but nothing keeps them equal: a hardening added to 1 list does not reach the other.

Change: none.

Worth fixing: yes
Value: medium
Effort: small
Reason: one exported `harden(&mut Command)` and a public `FIXED_CONFIG` in `horch_marketplace::git` remove the copy, and a parity test with a fake git binary stops future drift.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/17.patch

The patch adds the test `vcs::network::tests::network_commands_run_with_the_runner_environment`. It runs a fake git that prints its environment and arguments under `GitRunner::output` and `network::output`, and asserts the same environment and a superset of arguments. With the `harden` call removed from `network::output`, the test fails. The failure message prints only the names of the variables that differ, not their values. The patch changes 20 lines in `crates/horch-marketplace/src/git.rs`, outside the Own list.

## #416 VALID

Evidence: `crates/horch-core/src/vcs/network.rs:65` defines the global `TEST_BOUND_MS`, `crates/horch-core/src/vcs/network.rs:68` defines `set_test_bound`, and `bound` reads the global at `crates/horch-core/src/vcs/network.rs:77`. `crates/horch-core/tests/git_network_bound.rs:49` sets it for the whole test process, so no other test can share that binary.

Change: none.

Worth fixing: yes
Value: low
Effort: small
Reason: a `network::output_within(bin, dir, args, limit)` that `output` calls with `bound(args)` removes the global and the debug-only code path, and the integration test passes its bound per call.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/17.patch

The patch changes `crates/horch-core/tests/git_network_bound.rs` (18 lines) to call `output_within` and assert on the `Timeout` text. That test then no longer runs `Git::try_network`, so the conversion of `Timeout` into `Out.stderr` at `crates/horch-core/src/taskledger/git.rs:44-55` loses that test coverage. A reviewer can choose to add a bound field on `Git` instead, which keeps that coverage and touches `crates/horch-core/src/taskledger/git.rs`. Before the scope change, `cargo test -p horch-core --lib vcs::network` passed 4 of 4 tests and `cargo test -p horch-core --test git_network_bound` passed 1 of 1 test with the patch applied. The full ticket check did not complete before the scope change.

## Outside my scope

- `crates/horch-marketplace/src/git.rs:7` and `crates/horch-core/src/vcs/network.rs:28`: `FORBIDDEN_ENV` is also duplicated. The #408 patch removes the copy in `network.rs`.
