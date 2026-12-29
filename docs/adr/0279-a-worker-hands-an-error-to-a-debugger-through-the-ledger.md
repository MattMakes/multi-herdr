# A worker hands an error to a debugger through the ledger

A worker that meets an error outside its task had 2 choices: fix it and leave
its task, or send a `QUESTION` and wait. Now it runs
`horch ledger debug "<title>" --evidence <file>`. horch queues 1 task for the
teammate `debugger` in the same run, and the worker continues. Automatic
spawning starts the debugger
([ADR 0233](0233-horch-spawns-workers-for-startable-tasks-under-capacity-limits.md)),
so the worker starts no agent, and the fix has a worktree, a check and a land
step as every other task.

The command takes no check, because a Codex worker may run it outside its
sandbox
([ADR 0142](0142-a-codex-pane-leaves-its-sandbox-by-an-exact-execpolicy-prefix-and-changes-mode-through-its-tui.md)).
The fix uses the default check of the run, with the longest limit of a task
check (24 h): the default check is the run gate, and the usual limit stops it on
a busy computer. Neither the reporter nor the debugger chooses a weaker check. A
run with no default check refuses the command.

## Consequences

- A check that hangs is not stopped for 24 hours. The orchestrator gets the
  `NOTE` of a silent finish after 60 minutes, as for every task.
- The schema does not change: an error report is a `work` task with the task of
  the reporter as its parent, and it uses existing wait kinds and events. A new
  word in either list would need a migration.
- By default the reporter does not wait. With `--blocks-me` only its landing
  waits until the fix ends. A cancelled fix no longer blocks. The option is
  refused when the fix itself waits for the reporter, because both would wait
  without an end.
- When the task of the reporter goes back to the queue, the next worker starts
  it while the fix is open or cancelled.
- A task has at most 3 open error reports. The same title with the same evidence
  never queues twice in a run. A cancelled report can be queued again.
- A debugger cannot hand its error to another debugger. The rule looks at the
  persona and at the task, because a fallback persona can hold the task.
- A teammate with `spawn_only` is refused. The limit is read from the execution
  record, not from an environment variable that the worker can change.
- The end of the fix sends 1 `NOTE` to the reporter and to each worker whose
  landing it blocked, also when the fix is cancelled, because such a worker
  ended its turn.
- `debugger` runs at effort `high`: the cause is unknown, and a wrong fix sends
  the same error back.
