# 04: One integration test binary for horch-e2e

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus-hardening` · **Parallel:** yes
**Kind:** refactor
**Review:** none
**Check:** `cargo build --workspace --bins --locked && cargo test --workspace --locked && cargo clippy --workspace --all-targets --locked -- -D warnings`
**Skills:** `tdd`
**Own:** `crates/horch-e2e/Cargo.toml`, `crates/horch-e2e/tests/`
**Do not touch:** `Cargo.toml`, `Cargo.lock`, `crates/horch-e2e/src/`, `crates/horch/`, `crates/horch-core/`

Research: `docs/research/rust-compile-times.md`, candidate C1 and proposed ticket T-C. Pattern: ticket `docs/tickets/rust-compile-times/03-merge-tests-horch-core.md`, which landed before this ticket. Read `crates/horch-core/tests/all.rs` and copy its guard test.

## Goal

`horch-e2e` builds its integration tests into 1 test binary, named `all`. Every test that ran before still runs, and the merged binary is not flaky.

## Steps

1. Record the baseline test list: `cargo test -p horch-e2e --tests --locked -- --list`. The expected count is 384.
2. Read each `crates/horch-e2e/tests/*.rs` file for process-wide state: `set_var`, `remove_var`, `set_current_dir`, fixed ports, fixed file paths, global locks. Keep each such file as its own `[[test]]` target, or make its state per test. List each file and your choice in the DONE message.
3. Set `autotests = false` and add `[[test]] name = "all" path = "tests/all.rs"`, as ticket 03 did. Write `tests/all.rs` and the guard test `every_test_file_is_built`. Prove the guard fails on a probe file, then delete the probe.
4. Compare the test name sets before and after, with module prefixes removed. They must be equal.
5. Warning: the machine is shared. Run only 1 cargo test process at a time.
6. Run `cargo build --workspace --bins --locked`. Then run `cargo test -p horch-e2e --locked` 3 times. Run `uptime` before each run. Record the load and the result of each run.
7. If a test fails only in the merged binary, find the shared state that causes it. Fix the cause: make the state per test, or move that file to its own `[[test]]` target. Do not add retries. Do not mark a test `#[ignore]`. Then do 3 new green runs.
8. Measure the gain. With tickets 02 and 03 in place, add 1 blank line inside a function body in `crates/horch-core/src/heartbeat.rs`. Time `cargo test --workspace --no-run --locked` 3 times. Remove the blank line. The report expects under 6 s.

## Done when

The Check passes. 3 consecutive full runs of `cargo test -p horch-e2e --locked` are green, and the DONE message gives the load of each. The test name sets are equal. The DONE message gives the 3 incremental build times.
