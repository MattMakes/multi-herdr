# taskledger

## Purpose

The SQLite task ledger behind `horch ledger`: runs, tasks, claims, workers, the watchdog, the finish steps, deterministic stop, landing, and the triage of parked worktrees.

## Ownership

- `store.rs`, `schema.rs`, `model.rs`, `sql_words.rs`: the database, its schema and the status enums
- `runs.rs`, `tasks.rs`, `workers.rs`, `status.rs`, `stop.rs`, `outbox.rs`: the ledger operations
- `watchdog.rs`, `supervisor.rs`, `orchestrator.rs`, `orchestrator_heartbeat.rs`, `timer.rs`: liveness and wakes
- `presence.rs`: whether the orchestrator of a run is live, gone or unknown. `catch_up.rs`: the digest of what a new orchestrator missed
- `idle_nudge.rs`: the 1 line the watchdog types into a worker pane that stays idle for 600 s
- `evidence.rs`: the evidence folder (`evidence/` next to the ledger file) and the copy of a file into it with its SHA-256. `facts.rs`: the projection behind `horch ledger facts --records`. `searches.rs`: the `searches` and `search_hits` records, which hold a term count and a hash and never the query text
- `wait_reason.rs`: the `task_waits` spans. `run_state.rs`: the `run_states` spans
- `auto_spawn.rs`: the watchdog step that spawns workers for startable tasks under the pause, worker, load and pace guards ([ADR 0233](../../../../docs/adr/0233-horch-spawns-workers-for-startable-tasks-under-capacity-limits.md)). `run_merge.rs`: the 6 conditions and the merge of `horch ledger run merge` ([ADR 0234](../../../../docs/adr/0234-pull-request-auto-merge-is-operator-opt-in-and-gated-on-six-conditions.md))
- `finish/`: the finish steps of `horch ledger finish`
- `triage/`, `worktree_ops.rs`, `git.rs`: worktrees, landing and triage
- `import.rs`: the read of old JSON ledgers
- `map/`: the ticket map. `mod.rs` parses a map and its tickets, `own.rs` the `Own`, `Breaks down` and `Worktree` fields and the judgements in `MAP.md`, `report.rs` the parallelism report
- `contention/`: the causes, god-file evidence, history windows and worktree groups that `map/` uses. It never imports `map/`. `group.rs`: shared-worktree groups
- The CLI side lives in `crates/horch/src/cmd/taskledger/` and `crates/horch/src/cmd/taskledger*.rs`. The spec is `docs/specs/task-ledger.md`

## Local Contracts

- One ledger file per machine: `$HORCH_LEDGER_DB`, else `~/.horch/ledger.sqlite3`. Its path does not depend on the state root ([ADR 0001](../../../../docs/adr/0001-machine-wide-sqlite-task-ledger.md), [ADR 0066](../../../../docs/adr/0066-the-task-ledger-path-is-independent-of-the-state-root.md))
- A ledger moved by `HORCH_LEDGER_DB` with the default state folder is foreign (`Paths::foreign_ledger`), and so is a moved ledger for a run whose workspace has no pane registry in the state folder: no command starts its watchdog, and automatic spawning refuses. A ledger read starts no watchdog. A new read goes in `LedgerCommand::starts_a_quiet_watchdog` ([ADR 0236](../../../../docs/adr/0236-a-ledger-copy-starts-no-watchdog-and-spawns-no-worker.md))
- Every read-then-write runs in a `BEGIN IMMEDIATE` transaction ([ADR 0091](../../../../docs/adr/0091-ledger-read-then-writes-run-in-immediate-transactions.md))
- The schema migrates forward in place from a frozen version 1. Do not edit an old migration ([ADR 0092](../../../../docs/adr/0092-ledger-schema-migrates-forward-from-a-frozen-version-1.md))
- `Store::open_read_only` upgrades a ledger of an older schema first, through `Store::open` and its backup, and starts no watchdog and no courier. A failed upgrade is tried 1 time for each process. A reader of a ledger that it cannot upgrade, or that is newer, fails with 1 sentence that names both schema versions and what to do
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
- A no-commit task finishes as `done` with its outputs in `run_files` ([ADR 0235](../../../../docs/adr/0235-no-commit-tasks-with-check-none-finish-as-done-with-recorded-outputs.md))
- The finish pipeline keeps a passed step only while the tree it judged stands ([ADR 0088](../../../../docs/adr/0088-finish-keeps-a-passed-step-while-its-judged-tree-stands.md))
- A land fast-forwards the run branch under a lock ([ADR 0082](../../../../docs/adr/0082-a-land-fast-forwards-the-run-branch-under-a-repository-lock.md))
- `map/mod.rs` refuses a ticket whose primary or fallback persona is not in the loaded roster. Its `Selector` builds the category shortlist that `add-map --dry-run` and `horch ledger task` print. A ticket with no persona is refused with that shortlist while `AUTO_PERSONA_ENABLED` is `false`
- An old JSON ledger is imported without a change to the file ([ADR 0094](../../../../docs/adr/0094-old-json-ledgers-are-imported-without-changing-them.md))

The "Task ledger" section of `docs/adr/README.md` lists the other decisions.

## Work Guidance

- Read `docs/specs/task-ledger.md` before you change a command or a state
- A new status goes in the enum in `model.rs`. `sql_words.rs` holds the status groups that SQL uses, built from those enums

## Verification

- `cargo test -p horch-core --test all -- w5_status_words_scan:: taskledger_queue:: w3_finish_steps::`
- `cargo test -p horch-core --test all -- w3_taskledger_core_runs:: w3_taskledger_core_tasks:: w3_taskledger_core_status:: w3_taskledger_core_import::`
- Triage: `cargo test -p horch-core --test all -- i308_triage_apply:: i308_triage_facts:: i308_triage_reply::`
- End to end, after `cargo build --workspace --bins`: `cargo test -p horch-e2e --test all taskledger::`

## Child KEYS Index

- None
