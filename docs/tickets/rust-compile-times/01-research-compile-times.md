# 01: Measure the build and rank compile-time optimizations

<!-- horch-ticket: 1 -->
**Persona:** primary `researcher`, fallback `opus` · **Parallel:** no
**Kind:** report
**Review:** none
**Check:** none
**Own:** `docs/research/rust-compile-times.md`, `docs/research/rust-compile-times/`
**Do not touch:** `Cargo.toml`, `crates/`, `.cargo/`, `.github/`

Brief: `ai_docs/plans/rust-compile-times/brief.md`. Scope rules: `ai_docs/plans/rust-compile-times/decisions.md` (D2).

## Goal

The orchestrator gets a measured report. The report says where compile time goes in this workspace and which changes cut it. Each change has a measured or estimated gain, a risk and an exact edit.

## Facts you start with

- The workspace has 7 crates. See the root `Cargo.toml`.
- `crates/horch-e2e/tests/` has about 39 test files. `crates/horch/tests/` and `crates/horch-core/tests/` have about 93 entries together. Each integration test file is a separate test binary that links the crate graph.
- `ui-prop-tester` depends on `boa_engine`. `rusqlite` uses the `bundled` feature, which compiles SQLite C code.
- `.cargo/config.toml` does not exist. `[profile.dev]` is not set. `[profile.release]` sets only `strip = true`.
- The toolchain is Homebrew rustc 1.99.1 on macOS arm64. rustup is not installed.
- CI is `.github/workflows/ci.yml`. It uses `Swatinem/rust-cache` and runs `cargo test --workspace --locked` on ubuntu and macos.

## Steps

1. Do every measurement in your own worktree with its own `target/` directory. Run at most 1 cargo build or test process at a time. The machine is shared.
2. Record the machine load (`uptime`) before each timed run. Repeat a timed run if the load changes by more than 2.
3. Measure the baseline. Record wall time for each:
   - clean `cargo build --workspace` (debug);
   - clean `cargo test --workspace --no-run`;
   - incremental `cargo test --workspace --no-run` after you add 1 blank line to `crates/horch-core/src/lib.rs`;
   - incremental `cargo build -p horch` after the same edit;
   - clean `cargo build --release --bin horch`.
4. Run `cargo build --workspace --timings` and `cargo test --workspace --no-run --timings`. Copy the HTML reports to `docs/research/rust-compile-times/`. Name the 10 slowest units and the critical path.
5. Measure link time. Count the test binaries. Compare the time of the link step with the time of codegen.
6. Run `cargo tree -d --workspace` and list duplicate dependency versions. Find unused dependencies (`cargo machete` if installed, else read the code). Find dependency features that the code does not use.
7. Evaluate each candidate below. Try each one that is cheap to try, and measure it against the baseline. Mark each result as "measured" or "estimated".
   - merge integration test files of 1 crate into 1 test binary (`tests/main.rs` with `mod` lines), mainly `horch-e2e`, `horch`, `horch-core`;
   - `[profile.dev]` `debug = "line-tables-only"` or `debug = 0` for dependencies;
   - `[profile.dev.package."*"]` `opt-level`, and its effect on test run time;
   - `split-debuginfo` settings on macOS;
   - a faster linker (`lld` via `-C link-arg=-fuse-ld=lld`, the default ld-prime on macOS, `mold` on Linux CI);
   - `codegen-units` and `incremental` for dev and test;
   - `cargo nextest` for the test run;
   - `sccache` for local and CI;
   - fewer features or fewer dependencies (`boa_engine`, `rusqlite` bundled, `scraper`, `ureq`, `ratatui`, `clap` derive);
   - moving heavy dependencies out of the hot crate, or splitting a large crate;
   - CI changes: `CARGO_INCREMENTAL=0`, cache keys, `--locked` builds shared between jobs, debug info off in CI;
   - release profile: `lto`, `codegen-units`, `panic`, and their cost in build time against binary size.
8. Check that each proposed setting works on the stable toolchain on macOS, Linux and Windows. CI builds on Windows too.

## Report format

Write `docs/research/rust-compile-times.md` with these sections:

- `## Baseline`: a table of every measurement in step 3, with load and date.
- `## Where the time goes`: the timings result, the link cost and the test binary count.
- `## Candidates`: 1 row for each candidate in step 7. Columns: change, gain (seconds and %), measured or estimated, risk, platforms, exact edit.
- `## Recommended changes`: the ranked list to build. Group them into units that touch different files.
- `## Rejected`: each candidate you do not recommend, and why.
- `## Proposed tickets`: 1 entry per unit. Give the title, the owned files, the steps and the check command that proves the gain.
- `## Open questions`: decisions that the operator must make, each with your recommendation.

## Done when

`docs/research/rust-compile-times.md` exists with all 7 sections. Every number in it comes from a run you did, or is marked "estimated". The `--timings` HTML files are in `docs/research/rust-compile-times/`. You did not edit any file outside your Own paths.
