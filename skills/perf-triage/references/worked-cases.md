# Worked cases

Short patterns that come up often. Each still needs its own evidence on
the target.

## Out of memory on a cache host

Signals: OOM kills in the kernel log at a known time, `si` and `so` above
zero in `vmstat`, a tiny `available` figure and almost no page cache in
`free -m`.

Verdict: memory capacity is saturated. The triage note names memory as the
suspect and cites the kernel log lines, the swap columns and the available
figure. Memory pressure and disk contention can occur together, because
swap and reclaim add disk traffic. Clear CPU, disk or network only with
numbers sampled in the window of the OOM kills (for example run queue,
disk await, retransmits). Mark each one without such numbers "not
measured".

## Container CPU throttling after a release

Signals: p95 went up sharply after a deploy. The host CPU is far from full,
I/O wait is zero and TCP shows no retransmits. The thread sweep shows a large Runnable share.
The container has a CPU quota and the cgroup `nr_throttled` counter climbs
steadily.

Reasoning: threads wait for a CPU while the host has idle CPUs. The wait
comes from a limit placed on the container, not from host capacity.

Steps: state the chain (new release uses more CPU -> quota reached ->
throttling -> run-queue wait -> p95 rise). Propose a quota increase (or a
cheaper fix if the profile shows avoidable work), with its expected effect
and how to revert it. Wait for approval. After the change, read the same
throttle counter and the same p95 metric. Report before and after: the
counter stops climbing and p95 is back near its old value.

## High load with idle CPUs

Signals: load average far above the core count while CPUs are mostly idle.

Reasoning: Linux load includes uninterruptible waits. Check `vmstat` `r`
for CPU queueing, `vmstat` `b` and tasks in state `D` for blocked tasks,
and `iostat -xyz` await and queue size for disk queueing. Do not conclude
CPU overload.

## No root, so no off-CPU profiler

Put "off-CPU analysis" in the known unknowns of the report, with the reason.
The work goes on with unprivileged tools: `pidstat`, `vmstat`, `iostat`,
`sar`, the cgroup files the user can read.

## Root cause found, approval pending

Example: the connection pool is too small. Write the proposed change, the
evidence, the expected effect and the undo step. Send it to the
orchestrator. Until approval arrives, do not edit any
configuration and do not restart anything.

## Time inside the database client, quiet database host

Sweep the thread states of the app workers. If Runnable is large, the
time is CPU wait on the app host (for example a noisy neighbor or a quota),
not database work. Check `%steal` and throttle counters before blaming the
database team.

## Noisy off-CPU stacks

Keep all thread states in the capture, then group the stacks by wait type
and set the idle ones aside. For unresolved user frames, check symbols and
the unwind mode before advising a rebuild with frame pointers kept.
