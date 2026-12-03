# Issue triage 24: cli-selfupdate

Base: `fleet/issue-triage` at `0c612a4b`.

## #428 VALID

Worth fixing: yes
Value: low
Effort: small
Reason: a change to `boot_notice` can silently stop the doctor cache refresh, and a split into `refresh_release_cache` removes that trap in about 40 lines.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/24.patch

Evidence: `doctor_warning_text` calls `let _ = boot_notice(&ctx.paths.state_root, clock::now(), CURRENT, fetch)` and discards the notice (`crates/horch/src/cmd/selfupdate.rs:219`). It needs only the cache refresh inside `boot_notice` (`crates/horch/src/cmd/selfupdate.rs:169`).

Proposed fix: add `refresh_release_cache(state_root, now, fetch) -> Option<Cache>`, which reads the cache, fetches on a stale or absent cache, writes the cache and returns it. `boot_notice` calls it and only builds the notice. `doctor_warning_text` calls it directly. The patch adds the test `refresh_release_cache_writes_a_stale_cache_when_no_notice_is_due`.

## #429 VALID

Worth fixing: yes
Value: low
Effort: small
Reason: the 2 test seams have no reader outside debug builds, so a `cfg!(debug_assertions)` gate removes them from the shipped binary with no loss, but a process that controls the environment can already set `PATH` or `DYLD_*`.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/24.patch

Evidence: `target_dir` reads `HORCH_SELF_UPDATE_DIR` (`crates/horch/src/cmd/selfupdate.rs:328`) and `api_base` reads `HORCH_RELEASE_API` (`crates/horch/src/cmd/selfupdate.rs:415`) in every build profile. Every reader of the 2 variables runs a debug build: `crates/horch/tests/self_update_cli.rs:89`, `crates/horch/tests/r_cli_cmds_selfupdate.rs:110`, `crates/horch-e2e/tests/fleet18_observability.rs:16`, and the e2e harness runs `target/debug` (`crates/horch-e2e/src/lib.rs:203`). The shipped binary is a release build (`.github/workflows/release.yml:72`). No user doc names the 2 variables.

Proposed fix: add `const TEST_SEAMS: bool = cfg!(debug_assertions)` and `test_override(name, seams)`, which returns the environment value only when seams are on. `target_dir` and `api_base` read through it. The patch adds the test `test_override_reads_the_environment_only_with_test_seams`.

## #430 VALID

Worth fixing: yes
Value: medium
Effort: medium
Reason: the 2 copies of the download and digest code have already diverged, and `herdr-install` has no download timeout as a result.

Evidence: `crates/horch/src/cmd/selfupdate.rs:421` (`agent`), `:432` (`fetch_latest`), `:454` (`download`), `:471` (`sha256_hex`) and `:478` (`verify_digest`) duplicate `crates/herdr-install/src/net.rs:6`, `:15`, `:30` and `:35`. `herdr-install` calls `ureq::get` with no timeout and no `User-Agent` header (`crates/herdr-install/src/net.rs:7`, `:16`), and `horch` sets both.

Proposed fix: move `download`, `sha256_hex`, `verify_digest` and a timeout-aware agent into 1 shared module, for example `horch-core::net` or a new small crate, and make `herdr-install` and `horch` use it. Size: about 80 to 120 changed lines across 2 crates and 2 to 3 `Cargo.toml` files (`horch-core` gains `ureq`). Risk: it changes the crate dependency graph, and `herdr-install` gains timeouts that change its behaviour on a slow network.

## Outside my scope

- `crates/herdr-install/src/net.rs:7` and `crates/herdr-install/src/net.rs:16`: `fetch_text` and `download` have no timeout. A stalled server hangs `herdr-install` with no limit.
- `crates/herdr-install/src/net.rs:7` and `crates/herdr-install/src/net.rs:16`: the requests send no `User-Agent` header.
