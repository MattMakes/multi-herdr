# Issue triage 23: cli-context-messaging

Run branch commit: `0c612a4b`.

## #424 VALID

Evidence: `crates/horch/src/cmd/context.rs:207-209`. `build_row` claims a lost job, then writes `EVENT_FAILED` with `let _ = src.ledger.record_event(...)`. A failed write is dropped with no message.
Change: none on this branch. The patch adds `warn_unrecorded` and `record_or_warning` in `crates/horch/src/cmd/context.rs`, which print `horch: could not record <event> for <record id> (<error>)` to stderr. Tests in the patch: `a_failed_event_write_names_the_record_and_the_error`, `a_lost_job_row_shows_the_loss_when_the_ledger_write_fails`. A test helper `World::block_writes` adds an SQLite trigger that makes each session write fail.
Worth fixing: yes
Value: low
Effort: small
Reason: The loss already shows on the row, so the fix only makes a rare ledger write failure visible on stderr.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/23.patch

## #426 VALID

Evidence: `crates/horch/src/cmd/messaging.rs:239-249`. `enqueue_durable` has `#[allow(clippy::too_many_arguments)]` and takes 4 adjacent `&str` arguments and 2 adjacent `bool` arguments. The call site is `crates/horch/src/cmd/messaging.rs:144`, and the 2 tests near `crates/horch/src/cmd/messaging.rs:1408` and `:1433` pass the same positional list.
Change: none on this branch. The patch adds `struct DurableLine { workspace, role, from, line, original }` and `enum Courier { Later, NowKeepOnFailure, NowTakeBackOnFailure }`, and removes the `#[allow]`. Test in the patch: `courier_pick_names_each_flag_pair`. The 2 existing enqueue tests use the new types.
Worth fixing: yes
Value: medium
Effort: small
Reason: A swapped `take_back` flag changes whether queued mail is taken back, and the compiler cannot catch the swap today.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/23.patch

## #427 VALID

Evidence: `crates/horch/src/cmd/messaging.rs:727-731`. `note_check` writes `policy::EVENT_WARNED` with `let _ = src.ledger.record_event(...)`. If the write fails, the next `horch note` warns again and nothing says why.
Change: none on this branch. The patch calls the shared `context::warn_unrecorded` from #424. Test in the patch: `ctx_10_note_warns_when_the_warned_write_fails`.
Worth fixing: yes
Value: low
Effort: small
Reason: The fix shares the #424 helper and costs about 10 lines, but a failed ledger write is rare.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/23.patch

## Patch notes

- 1 patch covers all 3 issues: 2 source files changed, 130 insertions, 46 deletions.
- With the patch applied, `cargo test -p horch` passed (444 passed, 0 failed in the bin target) and `cargo clippy -p horch --all-targets -- -D warnings` exited 0.
- The patch changes no file outside **Own**.
- Gotcha: `SessionLedger::path()` is not the SQLite file. A test that opens the session database must use `horch_core::execution::store::session_db(&ctx.paths)`.
- Gotcha: the #424 and #427 behavior is a stderr line. Only `record_or_warning` returns the text, so only its test fails without the fix. The other 2 tests prove that the row and the warning line stay correct when the write fails.

## Outside my scope

- `crates/horch/src/cmd/messaging.rs:160`: `if role != "orchestrator" {} else if let Err(error) = sync_question_waits(...)` has an empty first branch. A single `if role == "orchestrator"` condition expresses the same logic.
