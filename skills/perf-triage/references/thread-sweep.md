# Thread sweep (TSA Method)

The TSA Method accounts for where each thread of interest spends its time.
Pick the threads that serve the slow work (request workers, the main event
loop, a batch thread), not every thread on the host.

## The 6 states

| State | Meaning | How to measure |
|-------|---------|----------------|
| Executing | running on a CPU | `pidstat -t -u 1 5` `%usr` + `%system`, `perf` samples |
| Runnable | ready, waiting for a CPU | `pidstat -t -u 1 5` `%wait`, `runqlat`, `perf sched` |
| Anonymous paging | stalled on a page fault for anonymous memory | major faults (`pidstat -t -r 1 5` `majflt/s`), delay accounting where enabled |
| Sleeping | waiting on I/O, a timer, the network or a child | off-CPU stacks (`offcputime`), `pidstat -t -d 1 5` `iodelay` |
| Lock | blocked on a mutex or other lock | off-CPU stacks ending in lock or futex wait paths |
| Idle | waiting for work | off-CPU stacks in the accept or poll path of an idle worker |

Express each state as a share of wall time over the same interval. The
shares should sum to about 100 percent. A large unexplained remainder means
a missing measurement. Record it as a known unknown.

## Order of attack

1. Sort states by share, largest first.
2. If Runnable or Anonymous paging is above about 10 percent (unsourced
   rule of thumb), deal with it first. A healthy system shows almost none of either, so a high value is
   a strong signal:
   - Runnable high: CPU saturation, a CPU quota, CPU affinity limits, or a
     noisy neighbor. Check `vmstat` `r`, `%steal`, the cgroup throttle
     counters.
   - Anonymous paging high: memory capacity. Go back to the memory rows of
     the resource sweep.
3. Otherwise drill into the largest state with `references/drill-down.md`.

## Pitfall: time that looks like a dependency

A request timer that attributes time to a client call (database, cache,
remote API) measures wall time between two points in the caller. That time
includes the caller's own waits: run-queue delay, paging, lock contention.
If the dependency looks quiet on its own host, sweep the caller's threads.
A large Runnable share there points at CPU contention on the caller, for
example a noisy neighbor, not at slow work in the dependency.
