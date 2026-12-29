# A worker hands an error to a debugger through the ledger

A worker that meets an error outside its task had 2 choices: fix it and leave
its task, or send a `QUESTION` and wait. Now it runs
`horch ledger debug "<title>" --evidence <file>`. horch queues 1 task for the
teammate `debugger` in the same run and the worker continues. Automatic
spawning starts the debugger ([ADR 0233](0233-horch-spawns-workers-for-startable-tasks-under-capacity-limits.md)),
so the worker starts no agent, and the fix has a worktree, a check and a land
step as every other task.

The command takes no check. A Codex worker may run it outside its sandbox, and
[ADR 0142](0142-codex-panes-escape-the-sandbox-only-by-an-exact-execpolicy-prefix.md) allows no such command to carry one. The fix uses the
default check of the run. A run with no default check refuses the command and
tells the worker to send a `QUESTION`.

The default check is the command of `horch ledger run gate`, which has no time
limit. The usual limit of a task check, 20 minutes, stops such a gate on a busy
computer, and then only the orchestrator could help with `set-check`. So the
fix gets the longest limit of a task check, 24 hours (`MAX_CHECK_TIMEOUT`). The
check stays the same: neither the reporter nor the debugger chooses a weaker
one.

## Consequences

- A check that hangs is not stopped for 24 hours. The orchestrator gets the
  `NOTE` of a silent finish after 60 minutes, as for every task. The land lock
  of a process that ended is free at once, whatever the limit.
- The ticket of the fix names the check and its limit.

- The schema does not change. An error report is a `work` task whose
  `parent_task_id` is the task of the reporter. `--blocks-me` is a row in
  `task_deps`. The landing wait uses the wait kind `reviewers`, and the note to
  the orchestrator uses the event `startable`, because a new word in either
  list needs a migration.
- By default the reporter does not wait. With `--blocks-me` its `land` step
  fails with "waits for a fix" until the fix ends. A cancelled fix no longer
  blocks. The close of a shared worktree waits for the fixes of all members.
- Only the landing waits. When the task of the reporter goes back to the queue,
  the next worker starts it while the fix is open or cancelled, and no note says
  that it waits for a cancelled fix. A task that waited for an error report
  before its first attempt does not start before the fix is done.
- `--blocks-me` is refused when the fix itself waits for the reporter, directly
  or through other tasks. Both would wait without an end.
- A task has at most 3 open error reports. The same title with the same
  evidence never queues twice in a run. A cancelled report can be queued again.
- A debugger cannot hand its error to another debugger. The rule looks at the
  persona and at the task, because a fallback persona can hold the task.
- A teammate with `spawn_only` is refused. The limit is read from the execution
  record, not from an environment variable that the worker can change.
- When the fix is done, the reporter gets 1 `NOTE` with the commit if its
  worker still runs. So does each other worker whose landing the fix blocked.
  When the orchestrator cancels the fix, the same workers get 1 `NOTE` that no
  fix comes, because a worker that waits for the fix ended its turn.
- `debugger` runs at effort `high`: the cause is unknown, and a wrong fix sends
  the same error back.
