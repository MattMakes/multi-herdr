# Issue triage 21: e2e fake-herdr and process

## #418 VALID

Worth fixing: yes
Value: medium
Effort: small
Reason: The fake answers a split of an unknown pane that real herdr refuses, so e2e tests can hide a split of a pane that does not exist.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/21.patch

Evidence: on the run branch (base `0c612a4b`), `split_pane` in `crates/horch-e2e/src/bin/fake-herdr.rs` returns `json!({"pane_id": format!("{from}-split")})` when no workspace holds the source pane. The `pane close` and `pane test-state` arms of the same fake already fail with `fake-herdr: no pane <id>` and exit 1 for an unknown pane.

The defect already hides real test bugs. With the fix in the patch, 3 tests in `crates/horch-e2e/tests/e2e.rs` failed: `bal_04_exit_code_3`, `bal_05_substituted_record_fields` and `bal_05_resume_uses_via`. They run `horch spawn --from-pane w1:p1` with no workspace `w1` in the fake's state. The `gated` helper did not seed one. Output: `herdr pane split w1:p1 --direction right --no-focus failed (exit status: 1): fake-herdr: no pane w1:p1`.

Patch content: `split_pane` returns `Option<Value>`, and the `pane split` arm prints `fake-herdr: no pane <id>` and exits 1. New unit test `tests::a_split_of_an_unknown_pane_is_refused`. The `gated` helper in `crates/horch-e2e/tests/e2e.rs` adds `seed_workspaces(&h, &[("w1", "alpha", 1)]);` (1 line outside Own). With that line, all 9 `bal_` tests pass.

## #419 VALID

Worth fixing: yes
Value: low
Effort: small
Reason: The fallback, its helper `highest_pane` and its test serve a state without `next_pane` that no writer can make.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/21.patch

Evidence: every writer of a fake-herdr workspace sets `next_pane`: the `workspace create` arm of `crates/horch-e2e/src/bin/fake-herdr.rs` (`"next_pane": 2`) and `seed_workspaces` in `crates/horch-e2e/tests/e2e.rs:804`. `crates/horch-e2e/tests/done_budget.rs:41` only edits panes of a state that the fake wrote. The state lives in the per-test root and never outlives a run.

Patch content: removes the `unwrap_or_else(|| highest_pane(..) + 1)` fallback, the `highest_pane` helper and the test `a_state_without_a_counter_starts_above_the_live_ids`. `split_pane` requires `next_pane`. The test `tests::pane_ids_are_never_reused_after_a_close` still covers the counter.

## #420 VALID

Worth fixing: yes
Value: medium
Effort: small
Reason: A `ps` failure makes the teardown leak check in `tests/fakes.rs` pass at exactly the moment it could not look.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/21.patch

Evidence: `processes()` in `crates/horch-e2e/src/process.rs:9` returns `try_processes().unwrap_or_default()`. Its only caller is the teardown leak check at `crates/horch-e2e/tests/fakes.rs:724`, which asserts that the list of left processes is empty.

Patch content: removes `processes`. The caller in `crates/horch-e2e/tests/fakes.rs` (2 lines outside Own) calls `try_processes().expect("ps lists the processes")`.

## Verification of the patch

With the patch applied: `cargo clippy -p horch-e2e --all-targets -- -D warnings` exits 0. The 2 `fake-herdr` unit tests pass. The 9 `bal_` tests in `tests/e2e.rs` pass. The full `cargo test -p horch-e2e` was not run again after the `e2e.rs` seed line: the scope change arrived first.

## Outside my scope

- `crates/horch-e2e/src/process.rs`: `commands_with_environment` (macOS arm) returns an empty map when `ps` cannot run. `harness.rs` uses it to find processes that name the test root, so a `ps` failure there hides a leak in the same way as #420.
- `crates/horch-e2e/src/bin/fake-herdr.rs`: the `workspace close` arm returns `ok` for an unknown workspace, while real herdr fails on an unknown id.
