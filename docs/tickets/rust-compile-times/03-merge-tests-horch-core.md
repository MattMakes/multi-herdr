# 03: One integration test binary for horch and horch-core

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** refactor
**Review:** none
**Check:** `cargo test --workspace --locked && cargo clippy --workspace --all-targets --locked -- -D warnings`
**Skills:** `tdd`
**Own:** `crates/horch/Cargo.toml`, `crates/horch/tests/`, `crates/horch-core/Cargo.toml`, `crates/horch-core/tests/`
**Do not touch:** `Cargo.toml`, `Cargo.lock`, `crates/horch-e2e/`, `crates/horch/src/`, `crates/horch-core/src/`

Research: `docs/research/rust-compile-times.md`, candidate C1 and proposed ticket T-B.

## Goal

Each of `horch` and `horch-core` builds its integration tests into 1 test binary, named `all`. The 3 `horch-core` files that change the process environment stay as separate test binaries. Every test that ran before still runs. A guard test fails when a new `tests/*.rs` file is not built.

## Steps

1. Record the baseline test lists before any edit: `cargo test -p horch-core --tests --locked -- --list` and the same for `-p horch`. Save them in your scratch folder. Expected counts: `horch-core` 638, `horch` 95.
2. In `crates/horch-core/Cargo.toml` and `crates/horch/Cargo.toml`, set `autotests = false` in `[package]`. Add:
   ```toml
   [[test]]
   name = "all"
   path = "tests/all.rs"
   ```
3. In `crates/horch-core/Cargo.toml`, add 1 `[[test]]` entry each for `arch_scan`, `baseline_oracles` and `r_runtime_skills_host_name`. They call `set_var` or `remove_var`, so they must keep their own process.
4. Write `tests/all.rs` in each crate. Add 1 line `#[path = "<file>.rs"] mod <file>;` for each other `tests/*.rs` file.
5. A file that starts with `#![cfg(...)]` keeps it. It is an inner attribute of the module and still works.
6. In `horch-core` test files, change each bare `mod common;` and `mod i308_support;` to a `#[path = "..."]` module, as the report says. Add `#[path = "common/warm.rs"] mod warm;` to `tests/all.rs` if the build needs it. Fix duplicate-module and unused-code warnings that the merge causes, without `#[allow]` on whole files.
7. Write a guard test `every_test_file_is_built` in each `tests/all.rs`. It reads `tests/*.rs` from `env!("CARGO_MANIFEST_DIR")`. It fails and names the file when a file is not `all.rs`, not a `mod` line in `all.rs`, and not a `[[test]]` path in that crate's `Cargo.toml`. Prove it fails first: add a scratch file `tests/zz_guard_probe.rs`, see the test fail, then delete the file.
8. Record the test lists after the change, as in step 1. The set of test names must be the same. Module prefixes change. Compare names with the prefix removed. Report any test name that is missing.
9. Run `cargo test --workspace --no-run --locked` and count the executables it prints. It must print at least 75 fewer than before.
10. Do not change test bodies, except the `mod` lines in step 6 and fixes that the merge forces. List each forced fix in your DONE message.

## Done when

The Check passes. The before and after test name sets are equal for both crates. The guard test exists in both crates, and you saw it fail on the probe file. Your DONE message gives the executable counts before and after.
