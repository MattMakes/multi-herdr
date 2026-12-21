# A ledger copy starts no watchdog and spawns no worker

A copy of the real ledger has active runs that name real workspaces, panes and
PIDs. No horch command starts a watchdog for a run of a foreign ledger, and
automatic spawning refuses each task with the reason `foreign_ledger`. A ledger
that `HORCH_LEDGER_DB` moves is foreign to a run in 2 cases (`foreign_ledger` in
`taskledger_watch.rs`):

1. The state folder is still the default one (`Paths::foreign_ledger`). It holds
   the real mail and the real role numbers.
2. The state folder has no pane registry for the workspace of the run
   (`herdr-orchestration-<workspace>`). Each fleet launch and each spawn writes
   that registry, so a real second install has it, and a scratch folder beside a
   copied ledger does not.

Case 2 exists because nothing reliable stopped a spawn there. The watchdog of a
copy ran `horch spawn` with `--from-pane` set to a pane of the real workspace.
Only the usage pace of the pool and a failed pane split stopped it.

The guard compares the 2 paths and not whether the variables are set. A worker
pane has `HORCH_LEDGER_DB` set to the default ledger, and a courier has
`HORCH_STATE_DIR` set to the default folder. A record of the ledger path in the
ledger itself was not chosen: a copy carries that record too, so a ledger that
the operator moves on purpose would look like a copy.

A start only from a command that runs in the workspace of the run was not
chosen. A worker that tests a copy often runs in that same workspace, so the
rule does not protect it. It also stops a command in another workspace from
starting a dead watchdog of the same project again.

Only a command that changes the work of a run starts a watchdog, also for the
real ledger (`Command::starts_a_quiet_watchdog` and
`LedgerCommand::starts_a_quiet_watchdog`). The list names the commands that
start one, so a new command starts none until it is added:

| Commands that open the task ledger | Starts a watchdog |
|---|---|
| `ledger` commands that write, `spawn`, `done`, `tell`, `note`, `inbox`, `compact`, `mode` | yes |
| `fleet`, `fleet stop`, `orchestration`, `pane-launch`, `register`, `mail courier` | yes |
| `worktree new`, `land`, `restore` and `triage apply`, `review` and `review answer` | yes |
| `telemetry` and its subcommands, `usage`, `cost`, `sessions`, `context`, `peek` | no |
| `ledger` commands that read, `ledger watch`, `inbox --roles`, `inbox --peek`, `review check` | no |
| `worktree list`, `worktree triage`, `skills`, `workflow`, `doctor`, `worker` | no |

The telemetry server opens the ledger read-only. Before this rule it started a
watchdog for each active run when the server ended.

## Consequences

- An operator who moves the ledger permanently also sets `HORCH_STATE_DIR`.
  Until then each command that would start the watchdog prints a warning with
  the reason.
- A dead watchdog of the real ledger is started again by the next command that
  changes the work of a run, or by a courier that ends.
- A copy of the ledger together with a copy of the state folder is not foreign.
  horch cannot tell it from a real install. Copy only the ledger.
- A run with no workspace is not checked by case 2. A watchdog that
  horch starts for it has no pane to split, so `horch spawn` refuses.
- `horch ledger watch` typed by hand on a foreign ledger still runs its checks,
  and they can stop a worker that the ledger names. Only its automatic spawning
  is refused. Do not run it on a copy.
- A moved state folder with the default ledger is not foreign. It keeps the
  warning of `ledger_isolation_warning`
  ([ADR 0066](0066-the-task-ledger-path-is-independent-of-the-state-root.md)).
