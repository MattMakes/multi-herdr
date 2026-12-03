# Issue triage 12: finish steps and outbox

## #391 VALID

Worth fixing: no
Value: low
Effort: small
Reason: The fallback costs 1 failed read per load, and its removal needs an operator cutoff release because v0.3.0, v0.3.1 and v0.4.0 wrote the old file.

Evidence: `crates/horch-core/src/taskledger/finish/codesweep.rs:284` (`load`) still reads `code-sweep-state.json` from `cx.evidence_dir`, saves it to the task path and removes the old file with `let _ = std::fs::remove_file`. Commit `09901529` wrote the state to the per-worker path. Commit `e3e1d93f` moved it to the task path and added the fallback. `comm -23 <(git tag --contains 09901529) <(git tag --contains e3e1d93f)` prints `v0.3.0`, `v0.3.1` and `v0.4.0`. So 3 released versions wrote the per-worker file. Neither the issue body nor the code states a removal condition, so the ticket rule forbids the removal.

Change: none.

Proposed fix: the operator names a cutoff release (for example "no supported install runs v0.4.0 or older"). Then delete the 5-line fallback in `load` and inline `load_state`. Size: about 10 lines. Risk: a worker that upgraded from v0.4.0 or older in the middle of a code-sweep round loses its round count and starts the sweep again from round 1. The cost of keeping the fallback is 1 failed `read` per load when the task file is missing.

## #392 VALID

Worth fixing: yes
Value: low
Effort: small
Reason: Replacing 4 copies of the literal `"reviewers"` with `workers::REVIEWS_WAIT` stops drift, but a separate wait kind would break the auto-clear that the comment-sweep wait needs.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/12.patch

Evidence: `crates/horch-core/src/taskledger/finish/comments.rs:20` was `const WAIT: &str = "reviewers";`, and `codesweep.rs` repeated the literal `"reviewers"` 3 times (in `wait_for_reviews`, `keep_waiting` and the pending-reviews check). `workers::REVIEWS_WAIT` (`crates/horch-core/src/taskledger/workers.rs:578`) is the 1 definition. The claim that the watchdog cannot tell the 2 waits apart is not correct: `watchdog::reviews_waiting` (`crates/horch-core/src/taskledger/watchdog.rs:934`) selects by step name (`CodeSweep`, `CommentSweep`), not by wait kind. The 2 waits also have different `reason` texts on the board. The shared kind is needed: `workers::waiting` (`workers.rs:664`) clears a `REVIEWS_WAIT` wait when every task id in it has ended, and the comment-sweep wait depends on that.

Change: none on the branch. The patch changes `crates/horch-core/src/taskledger/finish/comments.rs` and `crates/horch-core/src/taskledger/finish/codesweep.rs` to use `workers::REVIEWS_WAIT` in place of the 4 literal copies. The patch does not change behaviour, so it has no new test. The existing tests of the code-sweep and comment-sweep waits (`crates/horch-core/tests/w3_finish_steps.rs`, `crates/horch-e2e/tests/fleet18_messaging.rs`) cover the wait kind.

The patch does not give the comment sweep a separate wait kind. That change needs a list of review-like kinds in `workers.rs` (outside Own) and changes the kind value that the board and the ledger store. The benefit is small because the board already shows a different reason.

## #393 VALID

Worth fixing: yes
Value: medium
Effort: small
Reason: A reorder of `WORKTREE_COLUMNS` can swap TEXT fields silently, and the read-by-name fix is 14 lines plus 1 test that fails before it.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/12.patch

Evidence: `WorktreeRow::from_row` (`crates/horch-core/src/taskledger/finish/mod.rs:192`) read the row with `r.try_into()` into a 12-tuple. So the order of `WORKTREE_COLUMNS` (`mod.rs:188`) had to match the field order. `Task::from_row` (`crates/horch-core/src/taskledger/tasks.rs:89`) already reads by name.

Change: none on the branch. The patch changes `crates/horch-core/src/taskledger/finish/mod.rs`: `from_row` reads each field with `r.get("<column>")`. Its test `taskledger::finish::tests::a_worktree_row_is_read_by_column_name_not_by_position` selects the 12 columns in reverse order. Without the fix the test fails with `InvalidColumnType(1, "bytes_on_disk", Integer)`. With the fix it passes. The full `cargo test -p horch-core` was not run on the patch, because the scope change stopped it. `WORKTREE_COLUMNS` stays: the 3 queries use it, and it is no longer order-sensitive.

## #394 VALID

Worth fixing: yes
Value: medium
Effort: large
Reason: A crash between a ledger commit and its wake loses the orchestrator notice, but the fix moves 22 call sites in 4 command files into shared transactions.

Evidence: `outbox::write_now` (`crates/horch-core/src/taskledger/outbox.rs:74`) still opens its own immediate transaction. Its callers are `wake_as` and `reviews_in` in `crates/horch/src/cmd/taskledger_wake.rs`, plus 1 test helper in `watchdog.rs`. `grep -rn "wake_as(\|reviews_in(" crates/horch/src crates/horch-core/src` finds 22 call sites in 4 files: `taskledger.rs`, `taskledger_spawn.rs`, `taskledger_watch.rs` and `taskledger_wake.rs`. Each call site commits its ledger change first and calls the wake after.

Change: none.

Proposed fix: each call site makes its ledger change and calls `outbox::write` in the same `Store::immediate` closure, then sends after commit. Then remove `write_now` and `Written::Nothing`. Size: about 150 to 250 lines in 4 files outside Own, plus tests per call site. Risk: medium. Each call site has its own transaction shape, and some call sites send or spawn between the commit and the wake.

## Outside my scope

- `crates/horch-core/src/taskledger/finish/mod.rs:461`: `Step::from_row` reads by position with `r.try_into()` into an 11-tuple. It has the same defect as #393, with its own column list.
- `crates/horch-core/src/taskledger/finish/codesweep.rs:677`, `crates/horch-core/src/taskledger/finish/comments.rs:114`: both waits pass the literal `7 * 24 * 3600`, a copy of `workers::REVIEWS_WAIT_SECS` (`workers.rs:580`).
