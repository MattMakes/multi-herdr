# Issue triage 07: messaging mail and mailbox

## #381 VALID

Worth fixing: yes
Value: low
Effort: small
Reason: The removal deletes about 60 lines of dead legacy reads, but it must wait for a cutoff release because releases before v0.4.6 still write these files.

Evidence:

- The legacy read paths still exist on the run branch:
  - `crates/horch-core/src/messaging/mail.rs:321` `Mail::answer_path` names `answers/<role>.json`.
  - `crates/horch-core/src/messaging/mail.rs:351` `Mail::answered_at` reads that file and the `answers/<role>/` markers.
  - `crates/horch-core/src/messaging/mail.rs:646` `answer_markers` parses the marker names.
  - `crates/horch-core/src/messaging/mail.rs:312` `open_questions` hides a question when `answered_at` is newer than it.
  - `crates/horch-core/src/messaging/mail.rs:1104` test `an_answer_of_an_earlier_release_still_counts` pins the behavior.
- Commit `306bfe72` (2026-11-06) removed `Mail::answer` and `mark_answered`, the last writers. `git tag --contains 306bfe72` starts at `v0.4.6`. Releases `v0.4.1` to `v0.4.5` still write these files.
- The defect is real but small. A legacy answer only hides questions created before it. Every such question was written by a release before `v0.4.6`. `open_questions` deletes questions older than `ACK_RETENTION` (7 days, `mail.rs:14`) before it calls `answered_at` (`mail.rs:301`).
- The issue body states no removal condition. Its proposed fix needs a one-time migration first. Nothing in the code proves that every install ran `v0.4.6` or later for 7 days. The ticket forbids removing support for older-release data without such a condition, so the fix is out of scope.

Change: none.

Proposed fix: The operator sets a cutoff release, for example the first release 7 days or more after every known install ran `v0.4.6`. After it, delete `answer_path`, `answered_at`, `answers_dir`, `answer_markers`, the `answered` filter in `open_questions`, and the test `an_answer_of_an_earlier_release_still_counts`. `horch doctor` or the sweep can delete a left-over `answers/` folder. Size: about 60 removed lines in `mail.rs`, no added logic. Risk: low. A question that a pre-`v0.4.6` release asked and answered shows as open again for at most 7 days.

## #382 VALID

Worth fixing: yes
Value: medium
Effort: medium
Reason: The removal deletes a security-relevant copy path and a temp-dir scan over 4 files, but it must wait for a cutoff release because releases before v0.4.1 wrote the temp registry.

Evidence:

- The legacy temp-dir registry code still exists on the run branch:
  - `crates/horch-core/src/messaging/mailbox.rs:28` field `legacy_dir`, set by `with_legacy_root` at `mailbox.rs:45`.
  - `mailbox.rs:51`, `mailbox.rs:61` and `mailbox.rs:205` attach the legacy root on every constructor that callers use.
  - `mailbox.rs:105` `settle` runs on each read path (`mailbox.rs:96`, `mailbox.rs:101`, `mailbox.rs:171`, `mailbox.rs:255`). It checks the `.legacy-copied` marker (`mailbox.rs:399`) and calls `copy_legacy` (`mailbox.rs:123`) and `copy_plain_files` (`mailbox.rs:401`).
  - `mailbox.rs:346` `unregister` also removes role files from the legacy dir.
  - `crates/horch-core/src/messaging/private.rs:95` `check_shared` exists only for this copy.
  - `crates/horch-core/src/sweep.rs:56` `Scope::temp_root`, used at `sweep.rs:389` and filled at `sweep.rs:652`.
- Commit `87f4a6e7` (2026-10-29) added the copy. `git tag --contains 87f4a6e7` starts at `v0.4.1`. Releases before `v0.4.1` wrote registries to the temp dir.
- The cost per read is 1 `exists()` check on the marker after the first copy. The copy code has its own ownership and link checks, which is the security surface the issue names.
- The issue body proposes a cutoff release but sets none. No code states a removal condition. The fix also spans `private.rs`, `sweep.rs` and `sweep/tests.rs` beyond the 20-line limit outside **Own**. Both rules put it out of scope.

Change: none.

Proposed fix: The operator sets a cutoff release. After it, remove `legacy_dir`, `with_legacy_root`, `settle`, `copy_legacy`, `copy_plain_files`, `LEGACY_COPIED` and the legacy branch of `unregister` in `mailbox.rs`. Remove `private::check_shared` and its test. Remove `Scope::temp_root`, its scan in `sweep.rs`, and the `temp_root` fields in `sweep/tests.rs`. Size: about 150 to 200 removed lines over 4 files, including about 6 tests in `mailbox.rs`. Risk: low after the cutoff. A fleet that started before `v0.4.1` and still runs loses its registered roles. An old `herdr-orchestration-*` folder stays in the temp dir until the OS clears it.

## Outside my scope

- None found in the code read for this ticket.
