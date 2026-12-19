# Drill-down

Go where the sweeps point: the dominant thread state or the suspect
resource. Change one thing at a time in what you measure, and keep each
output with its command.

## Production safety

- Prefer tools that aggregate in the kernel and print a histogram or count
  (for example `runqlat`, `biolatency`, `offcputime` in folded mode) over
  tools that write one record per event.
- Run the first trace of any kind for less than 1 second. Check the
  overhead, then lengthen it.
- Every tool here reads state. None of them changes configuration.
- If a tool needs root or a kernel feature you do not have, write it down
  as a known unknown and move on with what works.

## On-CPU time dominates

1. Sample stacks at a modest rate. Start with a pilot under 1 second, for
   example `perf record -F 49 -a -g -o <scratch>/perf.data -- sleep 0.5`,
   or `-p <PID>` for one process. Check its overhead. Then a follow-up
   capture may run longer, for example `sleep 10`.
2. Render: `perf script` output folded and passed to the flame graph
   renderer.
3. Read the widest towers first. Look for code that should not run at all,
   repeated work, and lock spinning.
4. Outside production, `valgrind --tool=callgrind` counts instrumented
   events per call for one process (instructions by default, cache or
   branch events when enabled). These counts are not elapsed time and
   leave out waits. Name the event in the report.

## Sleep or lock time dominates

1. Sample off-CPU stacks with an in-kernel tool, for example
   `offcputime -f -p <PID> 5`.
2. Render them as an off-CPU flame graph.
3. Keep all thread states in the first capture. Lock waits such as futex
   waits are interruptible, so a state `D` filter drops them. Narrow by
   stack and wait type afterwards: set aside idle and scheduler frames,
   then group disk, lock and network waits.
4. If user-space frames show as hex or `[unknown]`, find the cause before
   advising a rebuild: check that symbols exist (a stripped binary, missing
   debug info, a JIT without a symbol map), and try another unwind mode
   (for example `--call-graph dwarf`). Advise a rebuild with frame
   pointers kept (for example `-fno-omit-frame-pointer` for C and C++)
   only when frame-pointer unwinding is what fails.

## Latency complaint

Split the request time into its parts: queue wait, on-CPU work, each
downstream call, disk I/O, lock wait. Use the app's own timers where they
exist, and the thread sweep to check what each timer really contains. Find
the part that grew compared with the "was it ever fast" baseline.

For storage latency, `biolatency` gives a histogram per device. For
scheduler delay, `runqlat`. The `iostat` await columns are means per
interval: they show a shift but can hide a slow tail, so use them for a
first look and `biolatency` or other per-I/O data for the distribution.

## Request-driven services (RED method)

For a set of services that handle requests, collect per service:

- Rate: requests per second.
- Errors: failed requests per second.
- Duration: a latency distribution (p50, p95, p99), not only the mean.

The service whose errors or duration moved first, or moved the most, is the
next place to run the USE and TSA sweeps.

## Memory growth inside one process

Outside production, `valgrind --tool=massif` shows heap growth by call
site. On production, use the memory rows of the resource sweep and the
process's major fault rate instead.
