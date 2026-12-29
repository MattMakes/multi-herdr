# taskledger

## Purpose

The SQLite task ledger behind `horch ledger`: runs, tasks, claims, workers, the watchdog, the finish steps, deterministic stop, landing, and the triage of parked worktrees.

## Ownership

- `store.rs`, `schema.rs`, `model.rs`, `sql_words.rs`: the database, its schema and the status enums
- `runs.rs`, `tasks.rs`, `workers.rs`, `status.rs`, `stop.rs`, `outbox.rs`: the ledger operations
- `tasks.rs`: the task row, its reads, `add` and the skill steps. `tasks/board.rs`: which queued task can start and what the others wait for. `tasks/claim.rs`: claims, reservations and handoffs. `tasks/change.rs`: fallback, cancel, set-check, refresh, hold and requeue ([ADR 0248](../../../../docs/adr/0248-a-task-changes-its-persona-after-2-failed-attempts.md), [ADR 0249](../../../../docs/adr/0249-a-requeue-after-failed-attempts-needs-a-change.md)). `tasks/cancel.rs`: the removal of the worktree of a cancelled task, only when it is proved empty and unused ([ADR 0277](../../../../docs/adr/0277-horch-removes-the-empty-worktree-of-a-cancelled-task.md)). `tasks/plan.rs`: how many workers to spawn for each persona. `tasks/gate.rs`: `GateSpec`, the hold and the `task_gates` row of a new gate, and the rule that no task waits for a gate with a default answer. `tasks/expand.rs`: the refusal to requeue a ticket with `Fan-out`. The 7 modules are private: callers use the `tasks::` paths
- `watchdog.rs`, `supervisor.rs`, `orchestrator.rs`, `orchestrator_heartbeat.rs`, `timer.rs`: liveness and wakes
- `wakes.rs`: `decide` turns a `Cause` into the wake for the orchestrator, or into nothing when the cause no longer holds. It owns the text, the event, the subject and the board key. A wake that needs only the observations of the watchdog is decided in `watchdog.rs`. The CLI (`taskledger_wake.rs`) sends the row
- `presence.rs`: whether the orchestrator of a run is live, gone or unknown. `catch_up.rs`: the digest of what a new orchestrator missed
- `idle_nudge.rs`: the 1 line the watchdog types into a worker pane that stays idle for 600 s
- `evidence.rs`: the evidence folder (`evidence/` next to the ledger file) and the copy of a file into it with its SHA-256. `facts.rs`: the projection behind `horch ledger facts --records`. `searches.rs`: the `searches` and `search_hits` records, which hold a term count and a hash and never the query text
- `debug.rs`: the error reports of `horch ledger debug`: who may report, the limits, the landing wait of `--blocks-me` and the notes when a fix is done ([ADR 0279](../../../../docs/adr/0279-a-worker-hands-an-error-to-a-debugger-through-the-ledger.md))
- `wait_reason.rs`: the `task_waits` spans. `run_state.rs`: the `run_states` spans
- `auto_spawn.rs`: the watchdog step that spawns workers for startable tasks under the pause, worker, load and pace guards ([ADR 0233](../../../../docs/adr/0233-horch-spawns-workers-for-startable-tasks-under-capacity-limits.md)), and stops a launch that keeps failing ([ADR 0247](../../../../docs/adr/0247-automatic-spawning-stops-a-launch-that-keeps-failing.md)). `run_merge.rs`: the 6 conditions and the merge of `horch ledger run merge` ([ADR 0234](../../../../docs/adr/0234-pull-request-auto-merge-is-operator-opt-in-and-gated-on-six-conditions.md))
- `finish/`: the finish steps of `horch ledger finish`. `finish/check.rs`: the check command, its timeout and its process group. A step that starts a program on the code of a worker starts it through `CodexSandbox::command`: in the pane sandbox for a Codex worker ([ADR 0085](../../../../docs/adr/0085-codex-worker-checks-run-in-the-pane-sandbox.md)), and in the `PaneCheck` of its pane when the parent of a sandboxed Claude pane runs the finish. In that parent each git command goes through the hardened `Git`, which refuses a network command other than `push_branch`, and a `fetch` or `ls-remote` of 1 ref. `finish/land.rs`: the rebase, the fast-forward and the push. `finish/locks.rs`: the land lock, the push lock and the PR lock of a repository. `finish/cleanup.rs`: the removal of a landed worktree and its hourly retry ([ADR 0250](../../../../docs/adr/0250-a-watchdog-retries-a-failed-worktree-cleanup-once-an-hour.md)). `finish/group.rs`: the finish of 1 task in a shared worktree, and the group close. `finish/hooks.rs`: the hooks of the 5 ledger events. `Tools::hooks` is `None` in a command that starts no hook; the CLI sets it with `tools_with_hooks`. `finish/clean_copy.rs`: the detached copy that a check runs on when a sibling has uncommitted files
- `gates.rs`: the state of a gate with a default answer (table `task_gates`): when it opens, its deadline, the answer of the operator and the default ([ADR 0260](../../../../docs/adr/0260-operator-gate-with-default-answer-and-timeout.md)). Each public function that changes a gate opens its own immediate transaction and takes `now` as a parameter
- `loops.rs`: the review loops (table `task_loops`). `report_of` reads the verdict and the open findings of a review, and `advance` queues the fix and the next review, or asks the operator after the last round, in the transaction that completes it ([ADR 0262](../../../../docs/adr/0262-artifact-review-loops-advance-in-completion-transaction.md))
- `triage/`, `worktree_ops.rs`, `git.rs`: worktrees, landing and triage. `gh.rs`: every `gh` call of the ledger, with a time limit. Its `create_pr` uses the open pull request when a create fails or hits the limit, and never that of a fork
- `import.rs`: the read of old JSON ledgers
- `map/`: the ticket map. `mod.rs` parses a map and its tickets, `own.rs` the `Own`, `Breaks down` and `Worktree` fields and the judgements in `MAP.md`, `workflow_fields.rs` the fields `Phase`, `Reviewers`, `Fan-out`, `Team` and `Loop` and the `Gate` cell, `report.rs` the parallelism report
- `contention/`: the rules on why tasks wait on each other. `map/` and `telemetry::query::run_board` both use them:
  - `causes.rs`: the resource causes and their remedies, the serial chains and the `Own` overlaps with no blocker
  - `god_files.rs`: `detect_god_files`, the evidence from the map, the past runs and git history
  - `git_history.rs`: 1 `git log --numstat` pass for each run, cached under the state root
  - `ledger_history.rs`: the window of 20 past runs (the newest runs that landed work, then the newest others), read from `task_files`, `task_waits` and `task_conflicts`
  - `grouping.rs`: `propose_worktree_groups`
- `group.rs`: the members of a shared-worktree group, the `Own` gate of a commit and `task_own_add`. `worktree_ops.rs` creates or joins the worktree of a group. `worktree_ops/intent.rs`: the intent of a worktree command that runs git, its lock and its repair
- The CLI side lives in `crates/horch/src/cmd/taskledger/` and `crates/horch/src/cmd/taskledger*.rs`. The spec is `docs/specs/task-ledger.md`

## Local Contracts

- One ledger file per machine: `$HORCH_LEDGER_DB`, else `~/.horch/ledger.sqlite3`. Its path does not depend on the state root ([ADR 0001](../../../../docs/adr/0001-machine-wide-sqlite-task-ledger.md), [ADR 0066](../../../../docs/adr/0066-the-task-ledger-path-is-independent-of-the-state-root.md))
- A ledger moved by `HORCH_LEDGER_DB` with the default state folder is foreign (`Paths::foreign_ledger`), and so is a moved ledger for a run whose workspace has no pane registry in the state folder: no command starts its watchdog, and automatic spawning refuses. A ledger read starts no watchdog. A new read goes in `LedgerCommand::starts_a_quiet_watchdog` ([ADR 0236](../../../../docs/adr/0236-a-ledger-copy-starts-no-watchdog-and-spawns-no-worker.md))
- Every read-then-write runs in a `BEGIN IMMEDIATE` transaction ([ADR 0091](../../../../docs/adr/0091-ledger-read-then-writes-run-in-immediate-transactions.md))
- Slow work stays out of a write transaction: every other `horch` process waits for the lock. `ExecutionStore::update` parses the session records before it takes the lock, and a change to 1 record by its id reads only that row
- Open a write transaction only with `Store::immediate` or `store::begin_write`: a source scan in `store.rs` fails on any other opener. The functions that start git, `gh`, Herdr, `hc` or a walk of a folder call `store::assert_no_open_write`, which panics in a debug build when the thread holds a write transaction. New slow work calls it too
- `horch ledger worktree` runs git with no transaction: it writes an `Intent` to `worktrees.reason`, runs git, then writes the result, all under the lock of that worktree. `intent::hold` and `intent::repair_run` repair the intent of a command that died, and never force git ([ADR 0264](../../../../docs/adr/0264-git-runs-outside-the-write-transaction-of-the-ledger.md))
- `finish::claim::claim_task` reads git before its transaction, and after it settles an intent on the worktree of the task and records the shared start. `prestage::release` writes the `Create` intent of the worktree again and undoes it with `intent::undo_create`. A caller that takes a worktree row to work in it calls `intent::settle` first
- `import::import` rolls back a pass that needs a git or disk fact it does not have, reads the fact, and runs again. The watchdog does the same with the answer of Herdr (`check_orchestrator` in `crates/horch/src/cmd/taskledger_watch.rs`), and so does a claim of a run (`take_on` in `crates/horch/src/cmd/taskledger_claim.rs`)
- `horch ledger run close` closes the run first and then calls `worktree_ops::remove_gate_folder` with no transaction. A gate row of a closed run that is still open means that the removal did not end: a 2nd `run close` finishes it
- A command that loses work when it gives up on a locked ledger sets `Settings::ledger_wait`: `taskledger::open` and `ExecutionStore::open_in` then wait that long. `horch spawn`, the start of a worker in its pane (`PaneWorker::enter_context`) and the steps of `horch ledger finish` do
- `finish/detach.rs` owns the run file of a running finish, detached or in the foreground. Only `claim` takes it, under a lock, so 1 finish of a worker runs at a time, and `clear` removes it only for the process that it names. A live `FINISH_WAIT` of the worker means detached: only that one mails its result. `settle_lost` fails the running steps of a run whose process is gone. The file stays until the worker is told, so a watchdog that dies in between tells it in the next pass. `finish-run.settled.json` next to it keeps the settled run and its note, so a later pass does not record the same run again
- `watchdog.rs` reads that run file on each check: a worker whose finish process lives is never `dead` while its agent process lives, with or without a `FINISH_WAIT`, because each progress line without `waiting:` clears that wait. A finish that writes to no file of its worker folder for 60 minutes gives the orchestrator 1 `NOTE`. A wait for the land lock writes a line every 30 s, so it is not silent
- A git call on a worktree without its `.git` file fails and never acts on the main checkout. A caller that must go on, such as the cleanup retry, records that error ([ADR 0266](../../../../docs/adr/0266-git-never-answers-for-the-parent-of-a-worktree.md))
- Take the main checkout of a folder from `Git::main_root`, never from the first line of `git worktree list` or the parent of the git folder: in a submodule and with `--separate-git-dir` these name the git folder. A linked worktree of a `--separate-git-dir` checkout is its own root when it is outside `.worktrees/`, because git does not record that checkout
- `horch ledger watch` ends with exit 0 when its ledger file is deleted or replaced. It compares the file it opened with the file at that path before each round (`fsx::FileAtPath`, [ADR 0161](../../../../docs/adr/0161-undelivered-lines-wait-as-durable-mail-for-a-courier.md)), and writes nothing to the new file
- `Store::trim_log` empties a write log larger than 16 MiB. Only the watchdog calls it, 1 time for each pass. An open reader defers it to a later pass
- The schema migrates forward in place from a frozen version 1. Do not edit an old migration ([ADR 0092](../../../../docs/adr/0092-ledger-schema-migrates-forward-from-a-frozen-version-1.md))
- A query that a timer repeats uses an index wherever one can serve it. The tests in `store.rs` explain each query of the functions that they run. Add the new query there, and its index in a schema version that is not released ([ADR 0276](../../../../docs/adr/0276-the-upgrade-to-schema-16-adds-the-polling-indexes.md))
- `step_back.rs` sets the schema 1 version back and keeps every row, so the migration from `step_back::TO_VERSION` must run again on its own tables. A new schema version that needs a way back changes `TO_VERSION` and `docs/ledger-schema-change.md` ([ADR 0274](../../../../docs/adr/0274-the-ledger-can-go-1-schema-back.md))
- `Store::open_read_only` upgrades a ledger of an older schema first, through `Store::open` and its backup, and starts no watchdog and no courier. A failed upgrade is tried 1 time for each process. A reader of a ledger that it cannot upgrade, or that is newer, fails with 1 sentence that names both schema versions and what to do
- A hook opens the ledger with `Store::open_current_until`: a lock holds it only until its deadline, and it never upgrades the schema, because an upgrade has no deadline
- A status word in SQL comes from the model enums. A quoted status literal outside `model.rs` and `schema.rs` fails `no_status_literal_in_ledger_sql`, which also scans `crates/horch/src/cmd/taskledger/` and `crates/horch/src/cmd/taskledger*.rs` ([ADR 0093](../../../../docs/adr/0093-ledger-status-words-come-from-the-model-enums.md))
- A cancel or a stop settles the ledger before any process is signalled ([ADR 0080](../../../../docs/adr/0080-a-cancel-or-stop-settles-the-ledger-before-any-signal.md))
- A git call from the ledger never forces and never loses work. Worktree triage never loses work ([ADR 0089](../../../../docs/adr/0089-ledger-git-calls-never-force.md), [ADR 0097](../../../../docs/adr/0097-worktree-triage-never-loses-work.md))
- Paths are stored and matched in canonical form ([ADR 0090](../../../../docs/adr/0090-ledger-paths-are-matched-in-canonical-form.md))
- A wake is an outbox row first and a send second ([ADR 0084](../../../../docs/adr/0084-a-wake-is-an-outbox-row-first-and-a-send-second.md))
- A run leaves its workspace only through `orchestrator::claim_on`, and only when `presence::of` says that its orchestrator is gone or the operator says so (`By::Operator`). "Unknown" never claims and never marks a notice as delivered ([ADR 0230](../../../../docs/adr/0230-a-run-changes-hands-only-when-its-orchestrator-is-provably-gone.md))
- A command that changes a run resolves it with `run_to_change` in `crates/horch/src/cmd/taskledger_claim.rs`. A read uses `resolve_run` and writes nothing. `rb_f03_every_ledger_command_says_whether_it_writes_and_claims` lists every command
- Message text, spawn briefs and handoff copies live in the task ledger and its evidence folder, never in telemetry. No store holds search query text ([ADR 0232](../../../../docs/adr/0232-inter-agent-messages-and-artifacts-are-durable-task-ledger-records.md))
- An event with a `mail_id` is a message. A `blocked` event is a ledger hold only when its `mail_id` is NULL, because a `BLOCKED:` message has the same kind
- A reader of a run created before schema v14 prints `not recorded` for a missing record. It never guesses a value
- `horch ledger facts` and `auto-spawn status` are in `READS` of `rb_f03_every_ledger_command_says_whether_it_writes_and_claims`. `auto-spawn pause`, `auto-spawn resume` and `run merge` are in `CLAIMS`
- A fix that `--blocks-me` names holds only the landing of a task that already had an attempt. `Task::waits_only_to_land_for` in `tasks/board.rs` decides it, and `wait_reason.rs` and `run_state.rs` use it too, so the recorded wait agrees with the claim. The query of `tasks::dependents` repeats the rule for a cancelled fix, so no wake says that the reporter waits for it
- A no-commit task finishes as `done` with its outputs in `run_files` ([ADR 0235](../../../../docs/adr/0235-no-commit-tasks-with-check-none-finish-as-done-with-recorded-outputs.md))
- The finish pipeline keeps a passed step only while the tree it judged stands ([ADR 0088](../../../../docs/adr/0088-finish-keeps-a-passed-step-while-its-judged-tree-stands.md))
- A land fast-forwards the run branch under a lock ([ADR 0082](../../../../docs/adr/0082-a-land-fast-forwards-the-run-branch-under-a-repository-lock.md))
- `map/mod.rs` refuses a ticket whose primary or fallback persona is not in the loaded roster. Its `Selector` builds the category shortlist that `add-map --dry-run` and `horch ledger task` print. A ticket with no persona is refused with that shortlist while `AUTO_PERSONA_ENABLED` is `false`
- `Worktree: none` on a report means no worktree: `Task::declares_no_worktree` reads it from the ticket snapshot. The spawn makes none, `worktree new` refuses, and only the step `check` runs, in the main checkout
- `contention/` imports neither `map/` nor `telemetry/`. A new cause, threshold or grouping rule goes there, never in a caller ([ADR 0237](../../../../docs/adr/0237-one-shared-contention-rules-module-serves-add-map-and-run-board.md))
- God-file evidence never refuses a map and never changes an exit code. `MAP.md` holds the judgement under `## God files` ([ADR 0238](../../../../docs/adr/0238-god-file-detection-supplies-three-source-evidence-for-judgement.md))
- `map/own.rs` refuses an `Own` folder without a trailing `/` and a reason, a path in `ai_docs/` and a whole crate. `add-map`, `refresh` and `task-own add` share these rules. `docs/specs/ticket-format.md` states them
- `Map::push_problem` refuses a map with a `Private:` line in a run that has a remote, when git does not ignore 1 of its files on the run branch. A git answer that it cannot read counts as not ignored. Every command that queues a map calls it before it writes a task
- An operator-visible change adds a fragment in `changelog.d/`, so no ticket owns `CHANGELOG.md` ([ADR 0239](../../../../docs/adr/0239-release-notes-use-changelog-fragments-joined-at-release.md))
- Schema v15 holds a shared worktree: `tasks.worktree_group` is set exactly when `worktree_mode` is `WorktreeMode::Group`, `worktrees.group_name` names the group, `worktree_group_tasks` has 1 row for each member and `task_commits` 1 row for each commit of a member ([ADR 0240](../../../../docs/adr/0240-disjoint-tasks-share-a-worktree-with-isolated-index-commits-and-group-close.md))
- A commit in a shared worktree goes through `Git::commit_paths_isolated`: the commit lock, a `GIT_INDEX_FILE` of the worker, and a refusal of each path outside the `Own` list
- Each new worktree gets its path and branch from `worktree_ops::past_old_rows`, so a name that an old row holds gets a suffix. A new row is written through `worktree_ops::add_recorded`: the row with its intent, then git, then the result. It undoes what it made when git or the write fails. Only `prestage.rs` reuses a leftover branch, and the intent keeps the commit to move that branch back to
- A task in a group finishes without `recheck`, `land`, `pr` and `cleanup`. They run once, at the group close: with the last open task, or by `horch ledger group land`
- An old JSON ledger is imported without a change to the file ([ADR 0094](../../../../docs/adr/0094-old-json-ledgers-are-imported-without-changing-them.md))

The "Task ledger" section of `docs/adr/README.md` lists the other decisions.

## Work Guidance

- Read `docs/specs/task-ledger.md` before you change a command or a state
- A new status goes in the enum in `model.rs`. `sql_words.rs` holds the status groups that SQL uses, built from those enums

## Verification

- `cargo test -p horch-core --test all -- w5_status_words_scan:: taskledger_queue:: w3_finish_steps::`
- `cargo test -p horch-core --test all -- w3_taskledger_core_runs:: w3_taskledger_core_tasks:: w3_taskledger_core_status:: w3_taskledger_core_import::`
- Triage: `cargo test -p horch-core --test all -- i308_triage_apply:: i308_triage_facts:: i308_triage_reply::`
- `map/`, `contention/` and shared worktrees: `cargo test -p horch-core --test all parallel_map::`
- End to end, after `cargo build --workspace --bins`: `cargo test -p horch-e2e --test all taskledger::`

## Child KEYS Index

- None
