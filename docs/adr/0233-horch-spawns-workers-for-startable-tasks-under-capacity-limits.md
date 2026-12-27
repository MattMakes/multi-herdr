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
3. The live workers of the run are fewer than `auto_spawn_max_workers`. The
   default is half the number of CPUs, and at least 2. A value in
   `policy.json` wins. With no value and an unknown number of CPUs, there is
   no cap.
4. The 1-minute load average of the machine, plus 4 for each new worker, is
   below the number of CPUs times `auto_spawn_max_load_factor` (default
   `1.0`). A new worker is a live worker of any run that horch spawned less
   than 120 s before the pass started, or during the pass.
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

## Why a new worker counts as load

A pass reads the load 1 time, before its first spawn, and a spawn takes about
8 s. On 2026-12-27 (32 CPUs, horch 0.7.16) 1 pass spawned 44 workers in 7.5
minutes on that 1 value, while the load average rose from 33.9 to 204. No
spawn was refused for load. A new read before each spawn is not enough: after
a step in the load, the 1-minute average shows 63% of it after 60 s and 86%
after 120 s, and an agent starts its builds later than its pane.

A fixed cost for a fixed time is the simplest rule that keeps the 50-task
test within its limit. It needs no new state, because the ledger has the spawn
time of each worker, and it also covers workers that another run or the
operator spawned.

- The cost of 4 comes from that burst: (204 - 33.9) / 44 is 3.9 for each
  worker. Later the same day 23 live workers gave a load of 46 to 72, which is
  2 to 3 for each worker.
- The time of 120 s is when the average shows most of the load of a worker.
- An idle machine with 32 CPUs still starts 8 workers in 1 pass. A smaller
  machine starts fewer at once: 2 with 8 CPUs. The next ones follow 120 s
  later if the load stays low.
- The cap of half the CPUs limits a run whose workers cause load late, for
  example with builds after 120 s. With 32 CPUs it is 16.

The files of a worktree are part of the cost. Measured with 2 runs of
`horch ledger worktree scratch` in this repository, which runs
`git worktree add`, on the same machine under a load of 46 to 62:

| Measure | Value |
|---|---|
| Files in 1 worktree | 7382 files, 74 MB |
| Elapsed time | 7.4 s and 4.3 s |
| System time | 3.0 s and 1.6 s |
| User time | 0.8 s and 0.8 s |
| CPU time of `mds_stores`, 25 s with no new worktree from this test | 15 s |
| CPU time of `mds_stores`, the add and the 25 s after it | 38 s |
| CPU time of `fseventsd`, the same 2 windows | 31 s and 32 s |

Other workers ran during the measurement, and each window was measured 1 time,
so the 23 s more of `mds_stores` is an indication and not a proof.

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
