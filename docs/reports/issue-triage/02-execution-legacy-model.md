# Issue triage 02: execution legacy and model

## #370 INVALID

Evidence:

- `LedgerRecordV1::compact_window` is at `crates/horch-core/src/execution/legacy.rs:86`. `Execution` (`crates/horch-core/src/execution/model.rs`) has no such field, and `from_execution` writes `compact_window: None` (`crates/horch-core/src/execution/store.rs:258`).
- `from_execution` rewrites an existing record in 1 place only: the resume branch of `upsert` (`crates/horch-core/src/execution/service.rs:288-294`). `insert_execution` (`crates/horch-core/src/execution/store.rs:607`) only adds new records, which have no window decision yet.
- A resume needs a record that is not working: `check_resumable` refuses a `working` record (`crates/horch-core/src/execution/plan.rs:171`). So no agent runs with the stored window when the rewrite drops it.
- The resume relaunch writes a new decision with `set_compact_window` (`crates/horch-core/src/harness/launch.rs:613`).
- The issue says that `horch context` can resolve a window that differs from what the running agent uses. No agent runs between the rewrite and the relaunch. The stored decision belongs to the exited launch, as do `pane` and `exit_code`, which `resumed_execution` also clears (`crates/horch-core/src/execution/plan.rs:400-426`). To keep it would show the old launch's decision for the new launch.

Change: none.

## #371 VALID

Worth fixing: yes
Value: low
Effort: medium
Reason: The rename is mechanical, but it touches about 140 lines in about 25 files and conflicts with parallel work.

Evidence:

- `pub type Record = LedgerRecordV1;` is at `crates/horch-core/src/execution/legacy.rs:32`.
- `grep -rn "LedgerRecordV1" crates --include='*.rs'` gives 137 lines. `Record` as the alias gives about 139 lines in 26 files, in `crates/horch`, `crates/horch-core` and `crates/horch-e2e`.

Change: none.

Proposed fix: rename every `Record` use of the alias to `LedgerRecordV1` (or the reverse), then delete the alias. Size: about 140 changed lines in about 25 files. Risk: low for behavior, because it is a mechanical rename. The cost is merge conflicts with other work that edits the same files.

## #373 VALID

Worth fixing: yes
Value: low
Effort: small
Reason: A derive removes a hand-written impl that silently skips any new field, with a 7-line change and 1 test.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/02.patch

Evidence: `HistoryEntry` derives no `PartialEq` (`crates/horch-core/src/execution/legacy.rs:7`). `crates/horch-core/src/execution/model.rs:153-157` has a manual `impl PartialEq for HistoryEntry` that compares `at`, `event` and `text`.

Change: none on this branch. The patch makes these changes:

- `crates/horch-core/src/execution/legacy.rs`: `HistoryEntry` derives `PartialEq` and `Eq`.
- `crates/horch-core/src/execution/model.rs`: the manual impl is deleted.
- Test: `execution::legacy::tests::history_entry_equality_is_derived_over_every_field`. It requires `HistoryEntry: Eq`, so it does not compile without the fix. It also checks that a change to each of the 3 fields makes 2 entries unequal. With the patch applied, `cargo test -p horch-core` passed 1981 of 1981 tests and `cargo clippy -p horch-core --all-targets -- -D warnings` exited 0.

## Outside my scope

- `crates/horch-core/src/execution/legacy.rs:117-155`: `impl Default for LedgerRecordV1` is written by hand. Every field except `kind` (`worker_kind()`) and `backend` (`Backend::Herdr`) uses its type's default value.
- `crates/horch-core/src/execution/model.rs:17-18`: `LEGACY_WORKING` and `LEGACY_DONE` repeat `STATUS_WORKING` and `STATUS_DONE` of `crates/horch-core/src/execution/legacy.rs:14-15`.
