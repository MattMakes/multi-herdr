# Rust compile times: measurements and ranked changes

Date of all runs: 2026-12-04, 14:01 to 14:57 MST.
Machine: Apple M3 Ultra, 32 cores, 512 GB RAM, macOS arm64, shared with other workers.
Toolchain: Homebrew rustc 1.99.1, cargo 1.99.1, LLVM 23.1.3. The linker is Apple ld-1267 (ld-prime).
Base commit: the `fleet/rust-compile-times` branch at the time of the run.

Every run used its own `target` directory inside the measurement worktree. At most 1 cargo process ran at a time.
Platform check: every recommended setting is a stable cargo key or stable Rust syntax, accepted by cargo 1.99.1 and inside the workspace `rust-version` 1.89. I ran it on macOS only. "All" in the Platforms column means the setting has no platform condition; Linux and Windows were not built here.
Raw numbers for every run are in `rust-compile-times/measurements.tsv`.
Wall, user and sys times come from `/usr/bin/time -p`. The first 25 rows have wall time only.

Load note: the load average rises to 20-40 during each run because the build itself uses all 32 cores.
"load before" is the 1-minute load average when the run started. External load was 3 to 5 cores (OrbStack, fseventsd, Time Machine).
Each experiment was repeated 2 or more times. Repeats agree within 1.5 s. The baseline was measured 4 times between 14:01 and 14:37 at loads from 8 to 30, and the incremental test build stayed at 15-17 s.

## Baseline

| Measurement | Command | Wall (s) | Load before | Repeats (s) |
|---|---|---|---|---|
| Clean debug build | `cargo build --workspace` | 29.6 | 6.5 | 27.5, 26.5, 25.2 |
| Clean test build | `cargo test --workspace --no-run` | 33.3 | 8.3 | 35.6, 35.7, 36.2, 29.6 |
| Incremental test build, blank line in `horch-core/src/lib.rs` | `cargo test --workspace --no-run` | 17.9 | 30.8 | 19.4, 16.3, 14.8, 17.0, 17.7, 16.0, 17.1 |
| Incremental test build, real body edit in `horch-core/src/heartbeat.rs` | `cargo test --workspace --no-run` | 17.0 | 34.8 | 16.7, 16.4, 17.2 |
| Incremental `horch` build, blank line in `horch-core/src/lib.rs` | `cargo build -p horch` | 3.4 | 30.5 | 3.1, 3.4 (real edit) |
| Clean release `horch` | `cargo build --release --bin horch` | 41.2 | 24.9 | 38.3 |

Release binary size: 32,400,880 bytes (stripped).

Two side facts from the baseline:

- The first `cargo build -p horch` after a `--workspace` build or a `cargo test` build takes 17-20 s, not 3 s. It recompiles 32-34 dependencies. The cause is feature unification: the workspace turns on extra features of 14 shared crates (`serde/rc`, `syn/full`, `ureq/json`, `getrandom/std` and others). `-p horch` alone does not, so cargo builds a second copy. Switching back costs the same again.
- The incremental test build has a very large kernel (sys) time: 250-300 s of sys against 49 s of user for a 17 s build. This cost grows with the number of codegen units (see `codegen-units` below).

## Where the time goes

Timings reports (copied from `target/cargo-timings/`):

- `rust-compile-times/build-workspace-timings.html`: clean `cargo build --workspace --timings`, 27.5 s.
- `rust-compile-times/test-no-run-timings.html`: clean `cargo test --workspace --no-run --timings`, 35.6 s.
- `rust-compile-times/test-no-run-incremental-timings.html`: incremental test build after the blank-line edit, 17.0 s.

### 10 slowest units, clean test build

| Unit | Duration (s) |
|---|---|
| `horch-core` lib, test mode (its unit tests) | 24.2 |
| `horch-core` lib | 14.3 (frontend 9.8, codegen 4.5) |
| `horch` bin, test mode | 7.8 |
| `boa_engine` | 7.8 |
| `horch` bin | 5.3 |
| `libsqlite3-sys` build script run (SQLite C code) | 4.8 |
| `ring` build script run (C and assembly) | 4.3 |
| `serde` | 4.0 |
| `ahash` build script run | 3.9 |
| `selectors` build script run | 3.8 |

### Critical path

Clean build and clean test build have the same critical path:
`proc-macro2` → `syn` → `serde_derive` → `serde` → `serde_yaml` → `horch-marketplace` → `horch-core` lib → `horch` bin.
`horch-core` starts at 9.8 s and ends at 24.1 s. `horch-core` (94,000 lines of source) is 14 s of the 35 s path.
`boa_engine`, `libsqlite3-sys`, `ring` and the HTML crates are off the critical path. They build in parallel with `horch-core`.

### Incremental test build

An edit in `horch-core` rebuilds 146 units: the `horch-core` lib, then every crate and test binary that depends on it.
The `horch-core` lib itself takes 3.4 s. The other 13 s are 145 test and bin crates that each take 2-5 s, competing for 32 cores.
Total CPU is about 320 s (user 49 s, sys 270 s) for a 17 s wall.

### Test binaries and link cost

- Test targets: `horch-core` 60, `horch-e2e` 38, `horch` 22, `ui-prop-tester` 12, `horch-marketplace` 1, plus 7 unit-test targets. `cargo test --workspace --no-run` prints 152 executables. CI runs 186 binaries, doc tests included.
- The 152 test executables use 1.4 GB on disk. The whole `target` directory is 4.9-6.1 GB.
- Link time was measured with a wrapper around `cc` as the linker:
  - clean test build: 231 links, 51.5 s of link time in total (max 0.9 s), against 350 s of total CPU;
  - incremental test build: 145 links, 39.8 s in total (mean 0.27 s), against about 320 s of total CPU.
- Link is about 12-15 % of CPU time. The larger cost per test binary is the codegen of each test crate and the kernel time of the incremental cache, not the link.

### CI (run 47300166099, 2026-12-04, all caches hit)

| Job | Compile (s) | Test run (s) | Step total |
|---|---|---|---|
| test (ubuntu-latest) | 91 | 391 (sum of 186 binaries) | 8 min 5 s |
| test (macos-15) | 132 | 607 | 12 min 26 s |
| build-windows | 87 | none | 2 min 1 s |

- `Swatinem/rust-cache` sets `CARGO_INCREMENTAL=0` (seen in the job log). It caches dependencies only, so every run compiles all 7 workspace crates and all test binaries.
- `cargo test` runs test binaries one after another. The test run is 75-80 % of the CI test job. The slowest binaries on macOS are `arch_scan` 67 s, `taskledger` 43 s, `scenario` 33 s, `hc_doctor` 31 s.
- A CI-like local run (`CARGO_INCREMENTAL=0`, dependencies built, workspace crates cleaned) uses 160 s of CPU (19 s wall on 32 cores). On a 4-core runner that is the 91 s compile.

## Candidates

Gains are against the measured baseline on this machine. "Incr test" is the incremental `cargo test --workspace --no-run` after an edit in `horch-core`. "CI CPU" is the CPU time of the CI-like run.

| # | Change | Gain | Measured or estimated | Risk | Platforms | Exact edit |
|---|---|---|---|---|---|---|
| C1 | Merge integration tests of `horch-core`, `horch`, `horch-e2e` into 1 test binary per crate | Incr test 17.0 → 5.7 s (-11 s, -66 %). Clean test 33-36 → 27.5 s (-6 to -8 s, -20 %). CI CPU 160 → 107 s (-33 %). `target` 6.1 → 4.7 GB | Measured (build only; tests listed, not run) | Medium. All tests of 1 crate run in 1 process. 3 files change process env (`set_var`/`remove_var`): `horch-core/tests/arch_scan.rs`, `baseline_oracles.rs`, `r_runtime_skills_host_name.rs`. More tests run at the same time, which can raise e2e flakes under load. With `autotests = false`, a new `tests/*.rs` file is not run unless it is listed | All. `#![cfg(unix)]` at the top of a file still works as a module attribute | Per crate: `autotests = false` and `[[test]] name = "all" path = "tests/all.rs"` in `crates/<crate>/Cargo.toml`. `tests/all.rs` has `#[path = "<file>.rs"] mod <file>;` for each file. In `horch-core`, change each bare `mod common;` / `mod i308_support;` to `#[path = "common/mod.rs"] mod common;` (10 files) and add `#[path = "common/warm.rs"] mod warm;` to `tests/all.rs`. Test count is the same before and after: 638, 95, 384 |
| C2 | `[profile.dev] codegen-units = 16` | Incr test 17.0 → 7.2-8.7 s (-9 s, -53 %). Sys time 270 → 60 s. Clean build 25-27 → 23.9 s. `cargo build -p horch` after an edit: 3.1 → 3.0-3.4 s (no change) | Measured | Low. Less parallel codegen inside 1 crate, but the edited crate measured the same. No effect on CI, where incremental is off and the default is already 16 | All | Root `Cargo.toml`: add `[profile.dev]` with `codegen-units = 16`. `cargo test` uses `profile.test`, which inherits `profile.dev` |
| C1+C2 | Both | Incr test 17.0 → 3.7-4.3 s (-13 s, -76 %). Real body edit: 17.0 → 4.3 s | Measured | As C1 | All | As C1 and C2 |
| C3 | `codegen-units = 4` | Incr test 6.5-9.8 s. `cargo build -p horch` after an edit 3.1 → 5.0 s (+60 %) | Measured | Slower edits of the crate you work on | All | Rejected in favor of 16 |
| C4 | `codegen-units = 64` | Incr test 13.4-14.1 s (-20 %) | Measured | Low | All | Rejected in favor of 16 |
| C5 | `[profile.dev] debug = "line-tables-only"` (with C2) | Incr test 7.2-8.7 → 6.9-7.2 s (-1 s). Clean test 32.9 → 27.1 s (-5 s). CI CPU 160 → 148 s (-8 %). `target` -0.6 GB | Measured | Debugger cannot show local variables. Backtraces keep file and line | All (stable since 1.71) | Root `Cargo.toml` `[profile.dev]`: `debug = "line-tables-only"` |
| C6 | `debug = 0` for all dev builds | Clean test 33.4 s (no clear change). CI CPU 160 → 145 s (-10 %); with C1 107 → 88 s (-18 %) | Measured | No line numbers in panic backtraces | All | Root `Cargo.toml` `[profile.dev] debug = 0`, or CI env `CARGO_PROFILE_DEV_DEBUG=0` |
| C7 | `[profile.dev.package."*"] debug = 0` or `"line-tables-only"` (dependencies only) | No change: incr test 8.0-8.3 s against 7.2-7.4 s with C2 alone; clean 32.1 against 32.9 s | Measured | Low | All | `[profile.dev.package."*"] debug = "line-tables-only"` |
| C8 | `[profile.dev.package."*"] opt-level = 1` | Clean test 33-36 → 42.7 s (+8 s, +25 %). `horch-core` unit test run 18.4-19.1 → 17.5-21.0 s (no clear change) | Measured | Slower clean builds and CI | All | `[profile.dev.package."*"] opt-level = 1` |
| C9 | `split-debuginfo = "off"` on macOS (default for dev is `unpacked`) | Clean 32.6 s, incr 17.1-18.3 s (no gain). `packed` adds a `dsymutil` step per binary | Measured (`off`), estimated (`packed`) | none | macOS only | none |
| C10 | `incremental = false` for dev and test | Incr test 17 → 18.8-20.4 s (+2 s, worse). Clean test 29.8 s (-4 s). CPU -55 % | Measured | Slower edit loop | All | `[profile.dev] incremental = false` |
| C11 | Faster linker | Link is 40 s of 320 s CPU in an incremental test build. macOS already uses ld-prime. `lld`/`ld64.lld` and `mold` are not installed. Linux x86_64 already uses `rust-lld` by default since Rust 1.90 (release notes, not tested here) | Estimated: under 5 % | Needs a tool on every machine and runner | Different per platform | none |
| C12 | `cargo nextest` in CI | Compile unchanged. Test run 391 s (ubuntu) / 607 s (macOS) is serial across binaries. Parallel binaries on a 4-core runner: estimated 40-60 % of the test run, bound below by `arch_scan` (67 s on macOS) | Estimated (`cargo-nextest` is not installed here) | Medium-high. Every test runs in its own process; tests that share files, ports or env can collide. e2e tests flake under load | Linux, macOS, Windows | CI: install with `taiki-e/install-action@nextest`, run `cargo nextest run --workspace --locked` and `cargo test --workspace --doc --locked` |
| C13 | `sccache` | Local: incremental builds are not cached by sccache. CI: rust-cache already restores dependencies; workspace crates change in every PR | Estimated: 0-10 s per CI job | Extra service and cache setup | All | none |
| C14 | Fewer features or dependencies | `boa_engine` (7.8 s), `libsqlite3-sys` (4.8 s), `ring` (4.3 s), `scraper`/`html5ever` are off the critical path. `clap` `derive` and `env` are both used. Removing them does not shorten the clean wall time | Estimated: 0-1 s wall, some CPU | Feature work, possible behavior change | All | none |
| C15 | Remove unused dependencies: `anyhow` in `ui-prop-tester` (normal) and in `horch-e2e` (dev); `json` feature of `ureq` in `herdr-install` | Under 1 s | Estimated (no `cargo machete`; found by reading the code) | Very low | All | `crates/ui-prop-tester/Cargo.toml`: delete `anyhow.workspace = true`. `crates/horch-e2e/Cargo.toml` `[dev-dependencies]`: delete `anyhow.workspace = true`. `crates/herdr-install/Cargo.toml`: `features = ["rustls"]` |
| C16 | Split `horch-core` (94,000 lines; 14 s on the critical path; 24 s unit-test target) | Estimated 5-10 s on clean builds, and smaller incremental rebuilds if `horch` only depends on parts | Estimated | High. Large refactor across crates | All | none in this report |
| C17 | One feature set for all builds (workspace-hack crate, for example `cargo hakari`) | The first `cargo build -p horch` after a workspace build: 17-20 → about 3 s | Estimated (from the 34 recompiled crates measured) | Adds a generated crate that must stay in sync. Stable `resolver.feature-unification` needs `-Zfeature-unification` (nightly) on cargo 1.99.1, tested | All | none in this report |
| C18 | Duplicate dependency versions | 13 crates have 2-5 versions (`rand` 0.8/0.9/0.10, `getrandom` 0.2/0.3/0.4, `hashbrown` x4, `html5ever` 0.27/0.29, `phf` 0.11/0.13, `digest` 0.10/0.11, `syn` 2/3, `rustix` 0.38/1, `unicode-width` 0.1/0.2, `itertools` 0.13/0.14). They come from `ui-prop-tester` (`boa_engine`, `tungstenite`), `herdr-docs-sync` (`scraper` against `htmd`) and `horch` (`ratatui`, `crossterm`). All are off the critical path | Estimated: CPU only, no wall gain | Upgrades of third-party crates | All | none |
| C19 | CI: `CARGO_INCREMENTAL=0` | Already set by `Swatinem/rust-cache` | Measured (job log) | none | All | none |
| C20 | CI: debug info off in the test job | CI CPU -10 % alone, -18 % with C1. Estimated 9-15 s of the 91 s ubuntu compile | Measured locally (CPU), estimated for CI | No line numbers in CI panic backtraces with `0`. `line-tables-only` keeps them for -8 % | All | `.github/workflows/ci.yml`, job `test`: `env: CARGO_PROFILE_DEV_DEBUG: line-tables-only` |
| C21 | CI: share 1 build between jobs, cache keys | `docs`, `release-lint` and `build-windows` use different profiles, commands or OS, so they cannot reuse the `test` build. rust-cache keys already include the job and OS | Estimated: none | none | none | none |
| C22 | Release `lto = "thin"` | 38.3 → 37.4 s, size +187 KB | Measured | Low | All | Rejected |
| C23 | Release `lto = true`, `codegen-units = 1` | 38.3 → 118.4 s (+80 s, 3x). Size 32.4 → 30.4 MB (-6 %) | Measured | Slower release builds | All | Rejected |
| C24 | Release `panic = "abort"` | Not measured | Estimated: small size gain | Changes behavior: `horch/src/cmd/messaging.rs` uses `catch_unwind` | All | Rejected |

## Recommended changes

Ranked by gain per unit of risk. Each unit touches different files.

1. **U1: dev profile** (root `Cargo.toml`). C2: `codegen-units = 16`. Incremental test build -9 s (-53 %). No CI effect, no risk to the release binary.
2. **U2: merge `horch` and `horch-core` integration tests** (`crates/horch/Cargo.toml`, `crates/horch/tests/`, `crates/horch-core/Cargo.toml`, `crates/horch-core/tests/`). C1 for 2 crates. Keep the 3 env-changing `horch-core` files as their own `[[test]]` targets. Add a guard test that fails when a `tests/*.rs` file is not listed in `tests/all.rs` and is not its own `[[test]]`.
3. **U3: merge `horch-e2e` integration tests** (`crates/horch-e2e/Cargo.toml`, `crates/horch-e2e/tests/`). C1 for the third crate. Separate from U2 because the e2e tests are the ones that flake under load. Prove 3 green full runs of `cargo test -p horch-e2e --locked` before landing.
4. **U4: CI debug info** (`.github/workflows/ci.yml`). C20 with `line-tables-only`. About -8 % CI compile CPU.
5. **U5: dependency hygiene** (`crates/ui-prop-tester/Cargo.toml`, `crates/horch-e2e/Cargo.toml`, `crates/herdr-install/Cargo.toml`). C15. Small gain. Lands only if no other unit owns these files at the time; otherwise fold it into U3.

Expected result of U1 to U3 together (measured with all 3 crates merged and `codegen-units = 16`): incremental test build 17 s → 4 s, clean test build 33-36 s → 27.5 s, CI test compile CPU -33 %.

## Rejected

- C3 `codegen-units = 4`: edits to the crate you work on get 60 % slower (3.1 → 5.0 s).
- C4 `codegen-units = 64`: C2 gives twice the gain with the same risk.
- C7 dependency-only debug settings: no measured gain.
- C8 dependency `opt-level = 1`: clean builds +25 %, no clear test-run gain.
- C9 `split-debuginfo`: no gain on macOS; it is a macOS-only setting.
- C10 `incremental = false`: incremental test builds get 2 s slower.
- C11 faster linker: link is a small share, and the linkers are already fast (ld-prime on macOS, rust-lld on Linux x86_64).
- C13 `sccache`: cannot cache incremental builds; rust-cache covers CI dependencies.
- C14 fewer features: the heavy crates are off the critical path.
- C16 split `horch-core`: high cost; the merge and `codegen-units` give most of the gain first. Revisit if clean builds matter more.
- C17 workspace-hack: helps only when switching between `-p horch` and workspace builds; adds a generated crate.
- C18 duplicate versions: CPU only, off the critical path, needs third-party upgrades.
- C21 sharing builds between CI jobs: the jobs build different things.
- C22, C23, C24 release profile: no build-time gain, or slower, or a behavior change. Release behavior and size stay as they are.
- C6 `debug = 0` locally: C5 gives the same gain and keeps line numbers.

C12 `cargo nextest` is the largest CI gain, but it changes how tests run, not how they compile. It is listed under open questions.

## Proposed tickets

### T-A: Set dev codegen-units to 16

- Own: `Cargo.toml`.
- Steps:
  1. Add `[profile.dev]` with `codegen-units = 16` to the root `Cargo.toml`.
  2. Measure incremental `cargo test --workspace --no-run --locked` after 1 body edit in `crates/horch-core/src/heartbeat.rs`, 3 times, before and after.
- Check: `cargo test --workspace --locked && cargo clippy --workspace --bins --release --locked -- -D warnings`. Gain proof: the incremental test build is under 10 s (baseline 16-17 s).

### T-B: One integration test binary for `horch` and `horch-core`

- Own: `crates/horch/Cargo.toml`, `crates/horch/tests/`, `crates/horch-core/Cargo.toml`, `crates/horch-core/tests/`.
- Steps:
  1. In each `Cargo.toml`, set `autotests = false` and add `[[test]] name = "all" path = "tests/all.rs"`.
  2. Write `tests/all.rs` with `#[path = "<file>.rs"] mod <file>;` for each test file.
  3. In `horch-core`, keep `arch_scan.rs`, `baseline_oracles.rs` and `r_runtime_skills_host_name.rs` as their own `[[test]]` targets, because they change process env.
  4. In `horch-core` test files, change each bare `mod common;` and `mod i308_support;` to a `#[path]` module. Add `#[path = "common/warm.rs"] mod warm;` to `tests/all.rs`.
  5. Add a guard test in `tests/all.rs` that lists `tests/*.rs` and fails on a file that is not a module of `all.rs` and not its own target.
  6. Compare `cargo test -p <crate> --tests -- --list` counts before and after (baseline: `horch-core` 638, `horch` 95).
- Check: `cargo test --workspace --locked && cargo clippy --workspace --bins --release --locked -- -D warnings`. Gain proof: `cargo test --workspace --no-run` prints at least 75 fewer executables.

### T-C: One integration test binary for `horch-e2e`

- Own: `crates/horch-e2e/Cargo.toml`, `crates/horch-e2e/tests/`.
- Depends on: T-B (same pattern and guard test).
- Steps:
  1. Do steps 1, 2, 5 and 6 of T-B for `horch-e2e` (baseline 384 tests).
  2. Run `cargo build --workspace --bins` and then `cargo test -p horch-e2e --locked` 3 times. Record the load average for each run.
  3. If a run fails only in the merged binary, limit the test threads for that binary or split it in 2, and report the cause.
- Check: `cargo test --workspace --locked && cargo clippy --workspace --bins --release --locked -- -D warnings`. Gain proof: incremental `cargo test --workspace --no-run` after a `horch-core` body edit is under 6 s with T-A and T-B in place.

### T-D: Line-table debug info in the CI test job

- Own: `.github/workflows/ci.yml`.
- Steps:
  1. Add `env: CARGO_PROFILE_DEV_DEBUG: line-tables-only` to the `test` job.
  2. Compare the "Finished `test` profile" time in the job log with run 47300166099 (ubuntu 91 s, macOS 132 s).
- Check: the CI `test` job is green on ubuntu and macOS, and the compile time in the log is lower.

### T-E: Remove unused dependencies

- Own: `crates/ui-prop-tester/Cargo.toml`, `crates/herdr-install/Cargo.toml`, and the `anyhow` line in `crates/horch-e2e/Cargo.toml` (or give this step to T-C).
- Steps:
  1. Delete `anyhow.workspace = true` from `ui-prop-tester` `[dependencies]` and from `horch-e2e` `[dev-dependencies]`.
  2. Change `herdr-install` `ureq` features to `["rustls"]`.
  3. Run `cargo build --workspace` once without `--locked` to update `Cargo.lock`, and commit the lock change.
- Check: `cargo test --workspace --locked && cargo clippy --workspace --bins --release --locked -- -D warnings`.

## Open questions

- Q1: Should CI use `cargo nextest` (C12)? The test run is 391 s on ubuntu and 607 s on macOS, and it is serial across 186 binaries. Recommendation: yes, as a separate trial ticket after T-C, on 1 OS first, with the e2e tests in a nextest test group with limited threads. Do not mix it into the compile-time tickets.
- Q2: Should local dev builds use `debug = "line-tables-only"` (C5)? It saves about 1 s per incremental test build and 5 s per clean build, but `lldb` loses local variables. Recommendation: no for the shared `Cargo.toml`. A developer who wants it can set `CARGO_PROFILE_DEV_DEBUG=line-tables-only` in their shell.
- Q3: Should `horch-e2e` be merged (T-C) given the known flakes under load? Recommendation: yes, but only after 3 green runs, because it is 38 of the 120 merged binaries.
- Q4: Should the workspace add a workspace-hack crate (C17) to stop the 15 s rebuild when switching between `cargo build -p horch` and workspace builds? Recommendation: no for now. Ask developers and scripts to use `cargo build --workspace`, which the e2e tests need anyway.
- Q5: The incremental build's kernel time (sys 250-300 s per 17 s build) is not explained. It falls with fewer codegen units and fewer test binaries. I did not trace its cause (for example APFS, Spotlight or endpoint security on `target/`). Recommendation: accept T-A and T-B, which remove most of it, and do not spend more time on the cause unless edits stay slow.
