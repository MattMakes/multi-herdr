# Methodical performance diagnosis with resource and thread sweeps

Spec `spec-methodical-performance-rca` for the skill `methodical-performance-rca`.

A guidance-only skill that makes the agent debug slow or unstable systems by a fixed order of questions and measurements instead of ad hoc commands. It frames the problem, does a quick host check, sweeps every resource for usage, queueing and faults, splits thread time into states, drills into the largest contributor, proves a causal chain, verifies a fix with the original measurements, and writes an evidence-backed report.

## Purpose

Give the agent a repeatable, evidence-first procedure for performance troubleshooting and root-cause analysis on Linux hosts, VMs and containers, ending in a written triage note, RCA or blameless postmortem where every claim points to a measurement.

## Triggers

- A host, virtual machine or container is reported as slow and nobody knows why.
- Latency got worse or throughput dropped after a release, a configuration edit or a change in traffic.
- Processor, memory, storage or network numbers look odd and the user wants them interpreted.
- A process stops responding or its worker threads accumulate.
- The user asks for triage, debugging or root-cause work on a performance problem.
- An outage needs an RCA document or a blameless postmortem backed by evidence.

## Outputs

- A short triage note that lists suspected and cleared resources, each with its numbers.
- An RCA report with the causal chain, the hypotheses that were rejected, and a table that maps each command to what it showed.
- A full blameless postmortem. It opens with a short overview and a statement of who and what was hurt. It then tells how the problem was noticed, gives a timeline of the investigation, and shows a table of evidence. It closes with the underlying cause, how service was restored, and the follow-up work that stops a repeat.

## Capabilities

- reads: Kernel and process statistics exposed under the proc and sys pseudo-filesystems on the target host, including container resource controller files
- runs: uptime, dmesg, vmstat, mpstat, pidstat, iostat, free, sar, top, perf, in-kernel tracing tools, flame graph renderer, valgrind

## Public contract

- constant `USE Method`: The published resource-oriented methodology that checks utilization, saturation and errors for each resource.
- constant `TSA Method`: The published thread state analysis methodology that splits a thread's time into states.
- constant `RED method`: The published service-level methodology based on request rate, errors and duration.

## Behaviors

- b1. Given The user reports a performance complaint., when The agent starts work, before it runs any measurement., then The agent pins down the problem: why the user believes something is wrong, whether it was ever fast, what recently changed in software, hardware or load, how big the problem is in latency or run time, who else sees it, and the environment details such as OS, versions and container or VM limits.
- b2. Given A Linux target and a framed problem., when The agent does the first quick check., then The agent runs a short set of standard read-only tools with a finite sample count each, looks at fault and queueing signals before busy percentages, and writes down every resource it clears together with the evidence. It treats the result as an approximate first look, because the samples are taken one after another and not at the same moment.
- b3. Given Memory output from the quick check., when The agent judges memory pressure., then The agent bases the judgment on available memory and on reclaim activity, not only on the free figure. It does not count minor page faults alone as proof of paging to disk.
- b4. Given A resource that has no measurement over the relevant interval., when The agent writes its findings., then The agent marks that resource as not measured or not resolved. It never marks it as cleared.
- b5. Given The quick check is done., when The agent runs the resource sweep., then The agent walks every resource it can find. Hardware includes the processors, the disks with both their throughput and their free space, the NICs, the RAM size, and the buses and controllers that connect parts. Software includes thread pools, mutexes, and the per-process limits on open files and process count. Imposed caps include per-user shell limits, container quotas, and limits that a hypervisor sets on a guest. For each one the agent checks faults first, then queueing, then busy percentage. A resource that is busy all of the time is a bottleneck candidate, and queueing evidence confirms it. The agent treats any amount of queueing as relevant. A fault count that is not zero and grows during the interval needs investigation. A resource that shows no problem is a useful result, because it makes the search smaller.
- b6. Given One or more threads of interest., when The agent runs the thread sweep., then The agent divides each thread's wall time into 6 states: on-CPU work, waiting in the run queue, blocked on anonymous page faults, blocked in sleep or I/O, blocked on a lock, and idle. It studies states from the largest share to the smallest. If run-queue wait or anonymous paging takes more than about 10 percent, the agent addresses those first, because a healthy system has almost none of either.
- b7. Given The sweeps show which state or resource dominates., when The agent drills down., then The agent follows the largest contributor. On-CPU time leads to a CPU profile and a flame graph. Sleep or lock time leads to off-CPU stack sampling rendered as a flame graph. A latency complaint leads to splitting the request time into parts. A set of request-driven services leads to rate, error and duration metrics per service. On production the agent prefers summaries that the kernel aggregates over a record of every event, and keeps first traces under 1 second.
- b8. Given A candidate cause., when The agent confirms the root cause., then The agent states a chain from trigger to mechanism to symptom where each link has evidence. It keeps rejected hypotheses on the record in testable form, asks why repeatedly (at most 5 times), and checks that removing the cause would prevent a repeat and that the cause accounts for all primary evidence.
- b9. Given A confirmed root cause., when The agent proposes a fix., then The agent picks the cheapest fix that works. Its order of preference is: stop doing the work, keep and reuse earlier results, do the work less often, do it later, do it at a quieter time, spread it over more workers, and only last lower the cost of each unit. The agent asks the user for explicit approval before any change such as an edit, a restart or a limit change.
- b10. Given An applied fix., when The agent verifies it., then The agent measures again with the same tools that produced the original evidence and shows the values before and after. A deployed change does not count as verified until the numbers confirm it.
- b11. Given The investigation is finished., when The agent writes the report., then The agent picks the report type that fits (triage note, RCA or postmortem), writes every date as an absolute date, and lists unknowns explicitly as known unknowns.
- b12. Given A required tool is absent or needs privileges the agent lacks., when The agent reaches the step that needs it., then The agent records the missing measurement as a known unknown in the report and continues. It does not skip the step silently.
- b13. Given Inputs, permissions or safety limits are missing or unclear., when The agent cannot proceed safely., then The agent stops and asks the user to clarify.

## Errors

- When a privileged instrument such as an in-kernel tracing tool or the CPU profiler cannot run, the agent names the gap as a known unknown in its output.
- When the user has not approved a change, the agent does not apply it and keeps to read-only diagnosis.
- When a resource lacks interval evidence, the agent reports it as unresolved instead of clearing it.

## Invariants

- Every claim in a report links to a command and the output that supports it.
- Diagnosis uses only read-only commands until the user approves a change.
- Faults and queueing are examined before busy percentage.
- Cleared resources stay in the record, each with its evidence.
- Numbers are quantified with units and before-and-after values where they apply.
- Low average busy time is never enough to rule out queueing, since short bursts hide inside long sampling windows.
- The agent does not tune settings at random until a symptom goes away.
- The agent does not blame a component owned by another team without data.
- An installed package or a green dashboard is not taken as proof of correct runtime state.
- The skill runs only local observability tools. It makes no network requests, handles no credentials and gives no destructive examples.
- The agent applies the skill only to machines that the user has permission to run and change.

## Test scenarios

- t1. Memory exhaustion on a web host. Expected: The agent names memory capacity queueing as the issue, lists processor, storage and network as cleared with their numbers, and cites the kernel log, swap activity and available memory as evidence.
- t2. Container CPU throttling after scaling. Expected: The agent identifies container CPU throttling as the cause, explains that heavy run-queue wait on a mostly idle host points to an imposed limit, asks approval to raise the quota, then verifies that throttling stops and p95 returns to near 70 ms using the same counters.
- t3. High load average with idle processors. Expected: The agent explains that Linux load counts tasks in uninterruptible wait, then checks run-queue length for CPU queueing and storage wait times for disk queueing instead of concluding the CPUs are overloaded.
- t4. Missing tracing privileges. Expected: The report lists off-CPU analysis as a known unknown and the investigation continues with the tools that work.
- t5. Remediation needs consent. Expected: The agent proposes the change and waits. It does not edit the configuration or restart anything.
- t6. Database time is misleading. Expected: The agent runs the thread sweep on the application threads and checks whether the time is run-queue wait from a noisy neighbor rather than real database work.
- t7. Noisy off-CPU stacks. Expected: The agent filters to uninterruptible waits only and advises rebuilding with frame pointers kept so that user stacks resolve.

## Open questions

- The bundled reference is a separate static code-audit skill. Mitigation removes it, so the rewrite ships only the main procedure. Confirm that no part of it belongs in this skill.
- The safety notes cite rules that are not in the bundle. The rewrite states the approval gate directly in the skill text instead of citing outside rules.
- The source names 3 related skills that are not in this bundle. The rewrite should either drop them or mention them as optional.
