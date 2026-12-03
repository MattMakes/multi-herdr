# Issue triage 05: harness codex and launch

## #376 INVALID

Evidence:

- `crates/horch-core/src/harness/codex.rs:333` removes the `broad_ledger_rule()` block in `ensure_rules`. `crates/horch-core/src/harness/codex.rs:365` builds that rule.
- `ensure_rules` has 1 production caller: the Windows `install_rules` at `crates/horch-core/src/harness/codex.rs:316` (`#[cfg(windows)]`). On macOS and Linux, `install_rules` at `crates/horch-core/src/harness/codex.rs:260` writes a private rules file per launch and never reads or writes the shared rules file. So the removal runs only on Windows, and only when a codex worker launches.
- The cost per run is 1 `String::replace` on a small file. The function writes the file only when the text changes, so a clean file is not rewritten (test `the_shared_rules_file_loses_the_old_broad_ledger_rule`, `crates/horch-core/src/harness/codex.rs:3013`).
- v0.4.0 (2026-10-29) wrote the rule. Commit `441a3599` stopped it; `git tag --contains 441a3599` starts at v0.4.1. No issue body or code states a removal condition, so the ticket forbids deleting the removal.
- The proposed one-time migration needs a new persistent "migration done" marker. That is new state and a new file, to save 1 string replace. The fix costs more than it gives.

Change: none.

## #377 VALID

Evidence: `type_resumed_prompt` (`crates/horch-core/src/harness/launch.rs:941`) takes 9 arguments under `#[allow(clippy::too_many_arguments)]`, with 2 `Option<&str>` values (`pane`, `orchestrator`). Its only callers are `start_typed_prompt` and 1 test in the same file. With the `#[allow]` removed, `cargo clippy -p horch-core --all-targets -- -D warnings` fails: "this function has too many arguments (9/7)".

Worth fixing: yes
Value: low
Effort: small
Reason: A `ResumedPrompt` struct with named fields removes the `#[allow]` and the swap risk in 1 file, and no behavior changes.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/05.patch

Change: none on this branch. The patch adds `ResumedPrompt`, cuts `type_resumed_prompt` to 4 arguments, and moves the test setup into 2 helpers (`fast_delivery`, `opencode_worker`) so the test stays under 100 lines. The horch-core tests and clippy passed with the first commit of the patch. They did not run again after the test helper split; `horch ledger complexity` reported 0 findings for it.

## #378 INVALID

Evidence:

- `crates/horch-core/src/harness/launch.rs:773` defines `POLL_SCHEDULE`: 0.5 s, 1 s, 2 s, then 59 waits of 3 s, 180.5 s in total. `crates/horch-core/src/harness/launch.rs:1029` polls on it in a detached thread that sleeps between polls.
- The issue says an id that appears after 3 minutes is never found. That is false. When the schedule ends, the launch marker stays on disk. `horch done` calls `record_session` (`crates/horch/src/cmd/messaging.rs:1092`), which calls `discover_now` (`crates/horch-core/src/harness/launch.rs:829`). `discover_now` runs the same search once more from the marker time when the ledger has no session id.
- The thread costs 1 sleeping thread and at most 62 cheap polls. `Discovery::stop` ends it early.
- The first proposed fix (an event from herdr or a watch on the sessions directory) changes the discovery architecture across harness adapters. The second (a total bound as a setting) adds a configuration key and a file format change for no reported failure.

Change: none.

## Outside my scope

- `crates/horch-core/src/harness/codex.rs:325`: `ensure_rules` carries `#[cfg_attr(not(windows), allow(dead_code))]`. On macOS and Linux it is reached only from tests.
