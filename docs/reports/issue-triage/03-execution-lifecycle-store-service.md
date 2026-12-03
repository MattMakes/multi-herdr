# Issue triage 03: execution lifecycle, store and service

## #372 VALID

Worth fixing: no
Value: low
Effort: small
Reason: Every current brief writer sets `resolved`, so the fallback only serves briefs from an older horch, and removing it needs an operator cutoff first.

Evidence: `crates/horch-core/src/execution/lifecycle.rs:594-597` still takes the teammate from `brief.resolved` and falls back to `roster.require(&brief.teammate)` when it is `None`. Every current brief writer sets the field (`crates/horch-core/src/execution/service.rs:197`, `resolved: Some(launch.teammate.clone())`), so only a brief from an older horch reaches the fallback. The brief schema keeps `resolved` optional (`crates/horch-core/src/messaging/brief.rs:40`), and the test `arc_07_brief_v1_readable` (`crates/horch-core/src/messaging/brief.rs:206`) asserts that a v1 brief with `"resolved": null` stays readable. The field dates from the first commit `a1e67984`, so all released versions write it. Neither the issue nor the code states a removal condition, and the issue asks the operator to decide a cutoff first. The ticket forbids removing support for older data without such a condition.

Change: none

Proposed fix: The operator sets a cutoff (for example: briefs of schema 1 are no longer read). Then `load_roster` returns an error that names the brief and says to respawn the worker when `resolved` is `None`, and `arc_07_brief_v1_readable` changes to expect that error. Size: about 15 lines in `lifecycle.rs` and `brief.rs`. Risk: low. A worker whose brief predates the cutoff fails to start instead of starting with the current roster entry.

## #375 VALID

Worth fixing: yes
Value: medium
Effort: medium
Reason: A spawn slower than 5 minutes on a loaded machine loses its ledger record, and the fix needs a new ledger field for the spawner pid.

Evidence: `crates/horch-core/src/execution/store.rs:67` defines `ABANDONED_AFTER` as 5 minutes. `ExecutionStore::recover_abandoned` (`crates/horch-core/src/execution/store.rs:681-684`) closes each `Planned` record with no `pane_id` that is older than this limit. `ExecutionService::spawn` calls it before each spawn (`crates/horch-core/src/execution/service.rs:85`). `LedgerRecordV1` (`crates/horch-core/src/execution/legacy.rs:36-90`) has no field for the spawner pid or its start time, so the store cannot ask `procid::is_same` (`crates/horch-core/src/procid.rs:21`) whether the spawner still runs. The defect is real: a spawn slower than 5 minutes loses its record, and a dead spawner is noticed only after 5 minutes.

Change: none

Proposed fix: Add `spawner_pid` and `spawner_started` (optional, `serde(default)`) to `LedgerRecordV1`. Set them in `ExecutionService::insert` from the current process. In `recover_abandoned`, treat a `Planned` record without a pane as abandoned when `procid::is_same` is false for its spawner, and keep the time limit only for records without these fields. Size: about 60 lines with tests. Risk: medium. It changes the ledger file format, which the ticket puts out of scope, and the `procid` check must work in the Codex sandbox (`procid::is_same_sandboxed`).

## #438 VALID

Worth fixing: yes
Value: medium
Effort: small
Reason: The fix is 60 lines with a test, and it lets every caller find a spawn cause with `e.chain()` instead of a hand-written downcast.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/03.patch

Evidence: `impl std::error::Error for SpawnError {}` (`crates/horch-core/src/execution/service.rs:50`) has no `source()`, and `Display` prints the cause of `LaunchFailed` and `Store` (`crates/horch-core/src/execution/service.rs:38-45`). `herdr_failed` (`crates/horch/src/main.rs:744-754`) downcasts to `SpawnError` and recurses into both variants before it walks `e.chain()`.

Change: none on this branch. The patch holds this change:
- `crates/horch-core/src/execution/service.rs`: `SpawnError::source()` returns the inner error of `LaunchFailed` and `Store`. `Display` no longer prints that cause: `LaunchFailed` prints `launch of <id> failed <stage>`, and `Store` prints `recording the spawn failed`. `{e:#}` prints each cause once.
- `crates/horch/src/main.rs` (outside Own, 7 lines removed): `herdr_failed` uses `e.chain()` alone.
- Test: `execution::service::tests::a_spawn_error_exposes_its_cause_through_the_chain` fails without the fix (the chain stops at `SpawnError`) and passes with it. The existing test `a_herdr_failure_in_the_codex_sandbox_says_to_run_horch_alone` in `crates/horch/src/main.rs` still passes with the simpler `herdr_failed`.

## Outside my scope

- `crates/horch-core/src/execution/service.rs:22`: `SpawnError::Plan` holds a `PlanError` and prints it in `Display`, and `source()` returns `None` for it. No caller needs its cause today.
- `crates/horch-core/src/messaging/channel.rs:1021`: the test `messaging::channel::tests::arc_30_codex_output_runs_codex_queue` is flaky under load. In the check of this ticket it panicked with `send message: NotDelivered(write channel request: Broken pipe (os error 32))` at a load average of 42 to 50. It passed 5 of 5 runs alone, and each run took 22 to 33 seconds.
