# horch spawns workers for startable tasks under capacity limits

The watchdog of a run spawns the workers. On each pass, after it checks and
reaps workers, it computes `plan-workers` and runs
`horch spawn <persona> --run <slug>` for each persona that needs a worker. The
orchestrator does not spawn for a startable task. A startable task that waits
for an orchestrator turn waits for the slowest actor of the run.

Before each spawn the watchdog checks its guards in a fixed order, and the
first guard that fails stops the spawn: the ledger is not foreign to the state
folder ([ADR 0236](0236-a-ledger-copy-starts-no-watchdog-and-spawns-no-worker.md)),
the run is not paused (`horch ledger auto-spawn pause`), the launch of the
task did not stop for repeated failures, and the worker count, the load of the
machine and the pace of the persona's pool are inside the limits of
`policy.json`. Exhausted pools and usage limits refuse the spawn, as
`horch spawn` does for an operator. The guards keep the spawn inside the
limits that the operator already sets for the machine and the pools. A refused
spawn is a recorded wait reason `spawn_refused` with a `SpawnRefusalReason`
word. An `auto_spawned` or `auto_spawn_refused` event is written when the
outcome changes, not on every pass.

The plan lists every queued task in claim order (priority, then seq) with why
it cannot start (`tasks::Board::plan`). The tasks are chosen greedily: each
one is checked against the running tasks and the startable ones before it. A
startable task holds its slot only when its persona has a live or starting
worker, so no task waits behind one that nobody will claim. A task with a
`held_reason` is never planned, so an operator hold, a workflow gate and a
parked task are never spawned for.

Automatic spawning does not repeat the same failed launch without an end.
When the workspace of the run is gone, it stops after the first failure, for
each task of the run. For each other failure, a task gets a small number of
tries with the same reason, with a wait between them that doubles up to a cap.
When the tries stop, the orchestrator gets 1 wake with the reason and the
choices: fix the cause and resume, move the task to its fallback, or cancel
it. horch does not change the teammate by itself.

A new worker counts as load. On 2026-12-27 1 pass spawned 44 workers on 1
reading of the load, while the load average rose from 33.9 to 204 on 32 CPUs. A
new reading before each spawn is not enough: the 1-minute average shows a step
in the load late, and an agent starts its builds later than its pane. So each
worker of any run that horch spawned in the last 120 s adds a fixed cost of 4 to
the load, which is the cost that the burst showed. This needs no new state,
because the ledger has the spawn time of each worker.

## Consequences

- The default worker cap of a run is half the number of CPUs. It limits a run
  whose workers cause load later than 120 s. A value in `policy.json` wins.
- A launch that a usage limit refused has its own rule. It never stops a task,
  because a pool resets by itself. It waits like a failed launch, and all tasks
  of the run for the same teammate share the wait. Without a wait, 1000 passes
  with an exhausted pool wrote 1000 rows. The wait ends early only when
  `horch spawn` would no longer refuse the teammate and a pool of it changed: a
  reset time alone moves with each new reading, and room in the quota view alone
  can still end in a refusal.
- An agent that ends before it claims its task counts as a failed launch, else a
  harness that starts and exits gets a new pane on each pass.

- The orchestrator hears of a startable task only when automatic spawning is
  blocked and a decision is needed, such as an exhausted pool with a fallback
  persona. It keeps the questions, the failures, the run controls and the
  decisions of the operator.
- `horch ledger auto-spawn pause` stops spawning for 1 run and changes no task
  and no running worker.
- A new guard is a new `SpawnRefusalReason` word and a new place in the order.
  The stop of a failing launch is the exception: it uses
  `harness_unavailable`, and the cause names the last failure.
- Review tasks change no code. They never conflict with running tasks on owned
  files and never wait for an exclusive task. An exclusive task waits for them
  instead.
- The workspace is gone only when the pane host lists its workspaces and does
  not name it. A match of the pane host's error text was rejected: it breaks
  without an error when the text changes, and the 2 pane hosts use different
  texts.
- 2 failure reasons are the same when they differ only in words that contain
  a digit, because a reason holds a launch id or a pane number. Failures with
  different reasons are tried without a limit, at the longest wait.
- A backoff without a limit was rejected: it repeats a try that cannot
  succeed.
- The count of failures is in the worker rows, so it survives a restart of the
  watchdog and needs no schema change. A count of the `auto_spawn_refused`
  events was rejected, because an event is written only when the reason changes.
- The stop is checked after the foreign ledger and the pause, and before the
  worker, load and pace guards. A changing load then writes no new refusal
  event, and so sends no second wake.
- A stopped task stays queued until the orchestrator acts. A `held_reason` on
  the task was rejected: the orchestrator could then not start a worker for it
  by hand.
- The count starts again after `horch ledger auto-spawn resume`, after a
  requeue or a fallback of the task, and after a worker of the task claimed it.
  `horch ledger requeue` refuses a queued task that has no hold, so the direct
  command for a stopped task is `horch ledger auto-spawn resume`.
