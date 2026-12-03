# Issue triage 18: workspace arrange and the telemetry label

## #409 INVALID

Evidence: `Snapshot::focus_state` (`crates/horch-core/src/workspace/arrange.rs:80`) returns `None` only when the active tab's layout has no `focused_pane_id`. `active_tab` always falls back to the orchestrator's tab, so the tab lookup does not fail. The tab-only fallback is the 7-line `let Some(before) = before else` branch of `restore_focus` (`arrange.rs:298`). `Layout::focused_pane_id` is optional in the parser (`crates/horch-core/src/workspace/model.rs:64`), and the test `a_layout_without_focus_or_zoom_still_parses` (`crates/horch-core/src/workspace/herdr.rs`) keeps a layout without the field valid. `horch doctor` checks a minimum version only for the Herdr app and hc (`crates/horch/src/cmd/doctor.rs:201`), not for the herdr CLI.

Reason: the proposed fix needs the herdr release that first reported `focused_pane_id`. The repository does not record that release, so the fix needs a lookup that this ticket cannot verify. The fix then adds a doctor gate to remove 7 lines. Without the fallback, a layout that omits the field gets no focus restore at all, which is worse than a tab-only restore. The cost is higher than the gain.

Change: none.

## #410 VALID

Evidence: `crates/horch/src/cmd/telemetry/mod.rs:26` defines `pub const WORKSPACE_LABEL: &str = "horch telemetry";`, a second copy of `arrange::TELEMETRY_WORKSPACE_LABEL` (`crates/horch-core/src/workspace/arrange.rs:17`). The test `the_telemetry_label_matches_the_one_tiling_skips` (`crates/horch/src/cmd/tilecmd.rs:39`) only compares the 2 copies.

Worth fixing: yes
Value: low
Effort: small
Reason: 1 import replaces the CLI constant and the comparison test goes away, so the compiler enforces 1 definition (2 lines changed in `telemetry/mod.rs`, 12 lines removed from `tilecmd.rs`).
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/18.patch

## #411 VALID

Evidence: `TileLock` (`crates/horch-core/src/workspace/arrange.rs:331`) creates an empty `tile.lock` file. `clear_stale` (`arrange.rs:371`) removes it when its mtime is older than `LOCK_STALE` (60 s, `arrange.rs:22`). A tile that runs longer loses its lock. A fresh lock left by a dead tiler blocks other tilers. A test showed this: on the current code, a fresh lock whose holder pid is dead makes `TileLock::at` wait the full 20 s `LOCK_WAIT` and return no lock.

Worth fixing: yes
Value: medium
Effort: small
Reason: `crate::fsx::DirLock` already records the holder's pid, start time and host and breaks a dead holder's lock at once, so `TileLock` can use it and drop `try_create`, `clear_stale` and its `Drop` impl (about 120 changed lines in `arrange.rs`, tests included).
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/18.patch

The patch holds the fixes for #410 and #411 together. Its #411 part sets `LOCK_STALE` to 1 hour, maps a `FsxError::LockTimeout` to "another tile is still running", and adds the tests `a_fresh_lock_whose_holder_died_is_taken_over_at_once` (fails on the current code), `a_live_holders_lock_is_waited_on` and `a_lock_file_an_older_release_left_is_taken_over`. The `arrange` tests passed with the patch: 7 of 7. The full Check did not run before the scope change.

Gotchas of the patch:
- An empty `tile.lock` file from an older release has no owner. `DirLock` breaks it after its 5 s ownerless grace. `fsx::remove_lock` renames it to `tile.lock.gone-<id>` and calls `remove_dir_all`. I did not verify that this call removes a plain file.
- An older horch and a newer horch that tile the same workspace at the same time do not exclude each other fully.

## Outside my scope

- `crates/horch-core/src/fsx.rs` `remove_lock`: when the lock path is a file, `remove_dir_all` on the tomb can leave a `<name>.lock.gone-<id>` file. I did not verify this.
- `crates/horch-core/src/workspace/arrange.rs` test `hcb_09_tilers_do_nothing_without_geometry` takes 30 s to 43 s at load average 30. It returns before it reaches the tile lock.
