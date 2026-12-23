# horch spawns workers for startable tasks under capacity limits

The watchdog of a run spawns the workers. On each pass, after it checks and
reaps workers, it computes `plan-workers` ([ADR 0095](0095-queued-tasks-are-planned-greedily-in-claim-order.md))
and runs `horch spawn <persona> --run <slug>` for each persona that needs a
worker. The orchestrator does not spawn for a startable task. Before each
spawn the watchdog checks 5 guards in this order, and the first guard that
fails stops the spawn:

1. The ledger is not foreign to the state folder
   ([ADR 0236](0236-a-ledger-copy-starts-no-watchdog-and-spawns-no-worker.md)).
2. The run is not paused (`horch ledger auto-spawn pause`).
3. The live workers of the run are fewer than `auto_spawn_max_workers`, when
   `policy.json` sets it.
4. The 1-minute load average of the machine is below the number of CPUs times
   `auto_spawn_max_load_factor` (default `1.0`).
5. The pace of the pool of the persona is at most `auto_spawn_max_pace`
   (default `1.5`), or a fallback pool is within that pace. Exhausted pools
   and usage limits refuse the spawn, as `horch spawn` does for an operator.

A refused spawn is a recorded wait reason `spawn_refused` with the reason
`foreign_ledger`, `auto_spawn_paused`, `worker_limit`, `load_limit`, `pool_pace`, `usage_limit`
or `harness_unavailable`. An `auto_spawned` or `auto_spawn_refused` event is
written when the outcome changes, not on every pass. A task with a
`held_reason` is never planned, so an operator hold, a workflow gate and a
parked task are never spawned for.

A startable task that waits for an orchestrator turn waits for the slowest
actor of the run. The guards keep the spawn inside the limits that the
operator already sets for the machine and the pools.

## Consequences

- The orchestrator hears of a startable task only when automatic spawning is
  blocked and a decision is needed, such as an exhausted pool with a fallback
  persona. It keeps the questions, the failures, the run controls and the
  decisions of the operator.
- `horch ledger auto-spawn pause` stops spawning for 1 run and changes no task
  and no running worker.
- A new guard is a new `SpawnRefusalReason` word and a new row in the order
  above. The exception is the stop of a launch that keeps failing
  ([ADR 0247](0247-automatic-spawning-stops-a-launch-that-keeps-failing.md)):
  it uses `harness_unavailable` and is checked between guards 2 and 3.
