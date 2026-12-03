# Issue triage 28: scripts-deps-live

## #440 VALID

Worth fixing: yes
Value: medium
Effort: small
Reason: each approved dependency must be added to 2 files today, and a 56-line patch makes `crates/horch-core/tests/nfr.rs` the only copy of the lists.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/28.patch

Evidence: `scripts/check-deps.sh:4-6` holds `allowed_core`, `allowed_horch` and `allowed_marketplace` as literal strings. `crates/horch-core/tests/nfr.rs` holds the same 3 lists in `nfr_05_no_new_runtime_crates` (`allowed_core`, `allowed`) and `nfr_06_dependency_allowlist` (`allowed`).

Patch content: `scripts/check-deps.sh` reads the 3 lists from `nfr.rs`, found by test function and variable name, and exits 2 when a list is missing or empty. `HORCH_NFR_RS` names another file to read, for the test. The parsed lists were equal to the literal lists, word for word. Test `nfr_05_check_deps_reads_the_allowlists_of_this_file` in `nfr.rs` (17 lines) removes `"rusqlite"` from a copy of `nfr.rs` and expects the failure `horch-core depends on 'rusqlite'`. It failed before the change and passed after it.

## #443 VALID

Worth fixing: yes
Value: medium
Effort: small
Reason: L10 can wait 3 minutes and then skip the perf check for a reason unrelated to performance, and a HEAD snapshot removes both problems.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/28.patch

Evidence: step L10 of `scripts/live/telemetry.sh` (the `need just L10` block) runs `just verify-perf` in the shared checkout, retries 3 times with `sleep 60` on `could not compile`, then reports SKIP.

Patch content: L10 extracts `git archive HEAD` into `$S/perf-src` and runs `just verify-perf` there with `CARGO_TARGET_DIR=$S/perf-target`, as `scripts/live/linux.sh` does for `SRC_MODE=head`. The retry, the `sleep 60` and the SKIP are gone. Test `nfr_02_live_perf_runs_on_a_head_snapshot` in `nfr.rs` (15 lines) asserts that L10 uses `git archive HEAD` and has no `sleep`. It failed before the change and passed after it. A live run of the new L10 commands on a snapshot of `0c612a4b` exited 0: `cold 10.877262083s (9.320158292s CPU), steady 52.17625ms`, `test result: ok. 2 passed`.

The patch holds both #440 and #443. Apply it with `git apply` on `0c612a4b` or later.

## #444 INVALID

Evidence: the issue offers 2 fixes. The second, "state in the docs that this text is unverified", was already true when the issue was filed. `docs/live-checks/unreal.md:75` at `877421c` and today: "PASS (source, not a live run) ... A live run would need a second UBT or a Live Coding editor; the script does not start them." `skills/ue-build-verify/references/log-reading.md:24` names the 2 UBT source files that hold the text. `scripts/live/unreal.sh` fails its `engine-version` step on any engine other than 5.8.x, so an engine change forces a new check of the cited source.

Reason: the first fix (start a second UBT while one runs) needs Unreal Engine 5.8 on the machine. No engine is installed here (`/Users/Shared/Epic Games` does not exist), so a new step cannot be run or verified. The step would add a timing-dependent race between 2 builds of about 1 hour each. That costs more than it gives over the pinned source citation.

Change: none.

## Commands and results

With the patch applied:

- `cargo test -p horch-core --test nfr -- nfr_05_check_deps nfr_02_live_perf` before the script changes: 2 failed.
- `cargo test -p horch-core --test nfr` after the script changes: 13 passed, 0 failed, 2 ignored.
- `./scripts/check-deps.sh`: exit 0.
- `cargo clippy -p horch-core --test nfr -- -D warnings` and `cargo fmt -p horch-core --check`: exit 0.

On this branch (report only): `python3 scripts/comments/comment_lint.py check`: exit 0.

## Outside my scope

- The patch changes `crates/horch-core/tests/nfr.rs`, outside Own: 2 tests, 32 lines.
- `crates/horch-core/tests/nfr.rs`: `deps()` and `all_deps()` hold almost the same TOML parse loop; only the section filter differs.
- `docs/testing-and-gates.md:100` says `scripts/check-deps.sh` holds the allowed dependencies. With the patch, the lists are in `crates/horch-core/tests/nfr.rs`, and that sentence needs a 1-word change.
