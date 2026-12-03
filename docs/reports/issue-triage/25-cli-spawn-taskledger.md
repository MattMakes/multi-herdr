# Issue triage 25: cli-spawn-taskledger

## #431 VALID

Evidence: `crates/horch/src/cmd/spawn.rs:643` still defines `refuse_competition_record`, called at `crates/horch/src/cmd/spawn.rs:516`. The competition kinds still exist in horch-core: `ExecutionKind::Candidate` and `ExecutionKind::Judge` at `crates/horch-core/src/execution/model.rs:90` and `:95`, parsed from `round_id` and `experiment_id` at `crates/horch-core/src/execution/store.rs:110-140`, and filtered at `crates/horch/src/cmd/sessionscmd.rs:199` and `:207`. Removing the spawn check alone would let `horch spawn --resume` resume a candidate or judge record. The real fix needs a one-time ledger migration that purges these records, then removal of the variants and fields across horch-core. Neither the issue nor the code states a removal condition for old ledgers.

Change: none

Worth fixing: no
Value: low
Effort: medium
Reason: The guard is 15 lines that keep old ledgers safe, while removal needs a ledger migration and edits across horch-core for no user-visible gain.

## #432 VALID

Evidence: `crates/horch/src/cmd/taskledger.rs:2495` adds `local_marketplaces(&ctx.paths.data_root)` to the search roots, and `crates/horch/src/cmd/taskledger.rs:2578` derives those roots from the `plugins/` ancestor of each absolute lockfile source. `complexity_cli` at `crates/horch/src/cmd/taskledger.rs:2540` finds the CLI only through these roots or `HORCH_COMPLEXITY_CLI`. A store installed from a remote marketplace, or a moved checkout, leaves no root that holds complexity-sweep, so the complexity step finds no CLI.

Change: none

Worth fixing: yes
Value: medium
Effort: medium
Reason: The complexity gate silently depends on where code-sweep was installed from, and the fix needs the skill store to install complexity-sweep (resolve its npm symlinks) or a shipped CLI artifact.

## #433 VALID

Evidence: `crates/horch/src/cmd/taskledger.rs:664-665` builds `[board_cmd, control_cmd, worker_side_cmd, admin_cmd]` and indexes it with `group_of(&command) as usize`. `Group` at `crates/horch/src/cmd/taskledger.rs:593` must list its variants in the same order. A reorder sends commands to the wrong handler without a compile error.

Change: none (patch saved)

Worth fixing: yes
Value: low
Effort: small
Reason: A 4-arm `match` on `Group` lets the compiler check the mapping and removes the `GroupCmd` alias and the `Copy` derive, in about 10 changed lines.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/25.patch

## #434 VALID

Evidence: `crates/horch/src/cmd/taskledger_watch.rs:88` returns `procid::alive(pid, None)` for a row without `agent_started`, so a reused pid reads as a live agent. The issue premise "rows recorded before start times were stored" is wrong: `agent_started` exists since the first ledger schema in commit `09901529` (#65, first tag `v0.3.0`), see `crates/horch-core/src/taskledger/schema.rs:147`. A row has no start time today only when `procid::start_time` failed at write time, which for a freshly spawned child means the process was already gone. The stop path already refuses such a row: `a_worker_without_a_start_time_is_not_signalled` at `crates/horch-core/src/taskledger/stop.rs:612`. The watchdog and the stop path disagree.

Change: none (patch saved). The patch removes the `(Some(p), None)` arm and changes the assertion in `the_agent_is_alive_when_its_pid_runs_with_the_recorded_start_time` to expect not alive. The changed test failed before the code change. The full check did not run because the scope change stopped the work.

Worth fixing: yes
Value: medium
Effort: small
Reason: A 1-line change makes the watchdog follow ADR 0002 and agree with the stop path, so a reused pid no longer keeps a dead worker's task stuck.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/25.patch

## Outside my scope

- `crates/horch/src/cmd/sessionscmd.rs:199` and `:207` filter on `round_id` for the same removed competition feature as #431.
- `crates/horch-core/src/procid.rs:11` `alive(pid, None)` answers true for any running pid. After the #434 patch, no non-test caller in `crates/horch` passes `None`; the e2e harness at `crates/horch-e2e/src/harness.rs:697` still can.
