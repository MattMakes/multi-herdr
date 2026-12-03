# Issue triage 14: telemetry context and cursor

## #400 VALID

Evidence: `crates/horch-core/src/telemetry/context.rs:503` still has `#[allow(clippy::too_many_arguments)]` on `scan_chunk` (`context.rs:504`). It takes 8 arguments, and 2 of them (`checked_to`, `marks`) are mutable scan state. The only caller is `search` at `context.rs:493`.

Change: none.

Worth fixing: yes
Value: low
Effort: small
Reason: A `Scan { needle, agent, checked_to, marks }` struct with a `chunk(file, len, chunk, pos)` method removes the `#[allow]` in about 40 changed lines and changes no behavior.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/14.patch

The patch adds the unit test `telemetry::context::tests::a_scan_keeps_its_state_between_overlapping_chunks`. It passed. The change is a refactor, so the test cannot fail on the old code except by not compiling.

## #401 VALID

Evidence:

- `crates/horch-core/src/telemetry/cursor.rs:90` defines `Cursor::fill_from_key`. `crates/horch-core/src/telemetry/store.rs:356` calls it in `load_cursors` on every load.
- The defect is real. A test cursor with key `claude|s-1|/tmp/a|b.jsonl` and empty fields loads as path `b.jsonl` and session id `s-1|/tmp/a`.
- Commit `cb98e706` (2026-10-07) added the `agent` and `session_id` fields. `git tag --no-contains cb98e706` prints nothing: every release from v0.2.0 to v0.5.6 writes the fields. Only pre-release builds wrote cursors without them.
- `cursor_of` at `crates/horch-core/src/telemetry/readers.rs:46` fills empty `agent`, `session_id` and `path` from the real values on each access. The back-fill is not necessary for a current cursor.
- A versioned `cursors.json`, as the issue proposes, is not necessary.

Change: none.

Worth fixing: yes
Value: low
Effort: small
Reason: Removing `fill_from_key` and its loop in `load_cursors` removes an ambiguous key parser that no released data needs, in about 40 changed lines.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/14.patch

The patch changes 1 file outside Own: `crates/horch-core/src/telemetry/store.rs`. It removes the loop in `load_cursors` and rewrites the test `an_old_cursors_file_loads_with_its_owners` (`store.rs:731`) as `an_old_cursors_file_loads_without_splitting_its_keys`, because that test specified the removed back-fill. The patch also adds `telemetry::cursor::tests::loading_does_not_split_the_key_into_fields`, which failed on the old code. The full `cargo test -p horch-core` run on the patch did not complete before the scope change. Run the Check again before you apply the patch.

## Outside my scope

None found.
