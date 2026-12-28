# Automatic spawning stops a launch that keeps failing

Automatic spawning ([ADR 0233](0233-horch-spawns-workers-for-startable-tasks-under-capacity-limits.md))
does not repeat the same failed launch without an end:

1. When the workspace of the run is gone, it stops after the first failure, for
   each task of the run. The workspace is gone only when the pane host lists
   its workspaces and does not name it.
2. For each other failure, a task gets at most 3 tries with the same reason. 2
   reasons are the same when they differ only in words that contain a digit,
   because a reason holds a launch id or a pane number.
3. Between the tries the task waits 30 s, then twice as long after each
   failure, up to 1 h.
4. When the tries stop, the orchestrator gets 1 wake with the reason and the
   choices: fix the cause and resume, move the task to its fallback, or cancel
   it. horch does not change the teammate by itself.

The count starts again after `horch ledger auto-spawn resume` (also on a run
that is not paused, and for a task that cannot start yet), after a requeue or a
fallback of the task, and after a worker of the task claimed it. An agent that
ends before the claim (`no_task`) counts as a failure: else a harness that
starts and exits gets a new pane on each pass, without an end. A stop for a gone workspace also ends when the run
moves to another workspace, or when a worker of the run starts.

The state is in the `launch_failed` and `no_task` worker rows, so it survives a restart of
the watchdog and needs no schema change. A launch that failed before
`horch spawn` wrote its row gets a row from the watchdog.

A launch that a usage limit refused (`REFUSED:`) has its own rule:

1. It does not count for the 3 tries. No launch was tried, and a pool resets by
   itself, so the tries never stop.
2. It waits as in point 3 above, with its own count. All tasks of the run that
   wait for the same teammate share the wait, because they need the same pools.
3. The wait ends early when `horch spawn` would no longer refuse the teammate
   and a pool of the teammate changed after the refusal: a window reset, a
   cooldown ended, or a new reading came.

Before, a refusal had no wait, for the reason in point 1. But each refused try
writes a `launch_failed` row, so 1000 watchdog passes with an exhausted pool
wrote 1000 rows. They now write 15. Point 1 keeps the old reason: a refusal
still never stops a task.

## Considered options

- A backoff without a limit: rejected. It repeats a try that cannot succeed.
- A match of the pane host's error text: rejected. It breaks without an error
  when the text changes, and the 2 pane hosts use different texts.
- A count of the `auto_spawn_refused` events: rejected. An event is written
  only when the reason changes.
- A `held_reason` on the task: rejected. The orchestrator could then not start
  a worker for it by hand.
- An end of the usage wait only at the `resets_at` of the quota view: rejected.
  A probe after the reset replaces that time with the next one, and the wait
  then goes on for up to 1 h.
- An end of the usage wait as soon as the quota view shows room: rejected. If
  `horch spawn` still refuses, each pass writes a row again.

## Consequences

- The refusal reason stays `harness_unavailable`, and the cause names the last
  failure. This is an exception to the last consequence of [ADR 0233](0233-horch-spawns-workers-for-startable-tasks-under-capacity-limits.md).
- The stop is checked after the foreign ledger and the pause, and before the
  worker, load and pace guards. A changing load then writes no new refusal
  event, and so sends no second wake.
- A stopped task stays queued until the orchestrator acts.
- `horch ledger requeue` refuses a queued task that has no hold. The direct
  command for a stopped task is `horch ledger auto-spawn resume`.
- Failures with different reasons are tried without a limit, at most 1 time in
  1 h after the 8th failure.
- After an operator clears a manual quota state, the usage wait ends with the
  next reading of the pool. `horch ledger auto-spawn resume` ends it at once.
