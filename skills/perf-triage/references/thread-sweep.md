# Thread sweep (TSA Method)

The TSA Method accounts for where each thread of interest spends its time.
Pick the threads that serve the slow work (request workers, the main event
loop, a batch thread), not every thread on the host.

## The 6 states

| State | Meaning | How to measure |
|-------|---------|----------------|
| Executing | running on a CPU | `pidstat -t -u 1 5` `%usr` + `%system`, `perf` samples |
| Runnable | ready, waiting for a CPU | `pidstat -t -u 1 5` `%wait`, `runqlat`, `perf sched` |
| Anonymous paging | stalled on a page fault for anonymous memory | swap-in and thrashing delay from delay accounting where enabled, off-CPU stacks in the swap-in fault path. A major fault count also counts file-backed faults and gives no time, so it does not measure this state |
| Sleeping | waiting on I/O, a timer, the network or a child | off-CPU stacks (`offcputime`), `pidstat -t -d 1 5` `iodelay` |
| Lock | blocked on a mutex or other lock | off-CPU stacks ending in lock or futex wait paths |
| Idle | waiting for work | off-CPU stacks in the accept or poll path of an idle worker |

Express each state as a share of wall time over the same interval. The
measurements overlap: off-CPU stacks can also hold run-queue delay, paging
and idle time. Give each off-CPU stack to exactly 1 state by its wait path
(fault path to paging, lock or futex path to lock, accept or poll of an
idle worker to idle, other blocking to sleeping). Where a tool cannot
separate them, report the overlapping measurements side by side and do not
add them into the sum. The shares that are separated should sum to about
100 percent. A remainder no measurement explains stays unresolved. Record
it as a known unknown.

## Order of attack

1. Measure the same threads in a baseline window (the "was it ever fast"
   period), if one exists.
2. Start with the state whose share grew most and that ties to the
   symptom:
   - Runnable grew: CPU saturation, a CPU quota, CPU affinity limits, or a
     noisy neighbor. Check `vmstat` `r`, `%steal`, the cgroup throttle
     counters.
   - Anonymous paging grew: memory capacity. Go back to the memory rows of
     the resource sweep.
3. With no baseline, drill into the largest state with
   `references/drill-down.md`.

## Pitfall: time that looks like a dependency

A request timer that attributes time to a client call (database, cache,
remote API) measures wall time between two points in the caller. That time
includes the caller's own waits: run-queue delay, paging, lock contention.
If the dependency looks quiet on its own host, sweep the caller's threads.
A large Runnable share there points at CPU contention on the caller, for
example a noisy neighbor, not at slow work in the dependency.
