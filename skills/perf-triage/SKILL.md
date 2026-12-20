---
name: perf-triage
description: Use when a Linux machine, virtual machine or container is slow or unstable - latency or throughput got worse after a deploy, a config change or a change in traffic, resource counters look odd, a process stalls or its thread count climbs - or when a triage note, a root-cause report or a blameless postmortem must rest on measured data. Measure-first diagnosis in a fixed order.
---

# perf-triage

Diagnose a slow or unstable Linux system in a fixed order. Each step narrows
the search, and each conclusion rests on a command plus the output it
produced. Do not jump to tuning. Do not run ad hoc commands outside this
order.

## What this skill touches

- Network: none. The skill sends no requests and handles no credentials.
- Reads: kernel and process counters that the target host exposes in its
  proc and sys virtual filesystems, including the container's cgroup
  controller files (for example `cpu.stat`, `memory.events`). Needed to see
  usage, queueing and faults that tools summarize.
- Writes: profile files only. `perf record` writes `perf.data`, and
  `valgrind` writes `callgrind.out.<PID>` or `massif.out.<PID>`. Put them
  with `-o` (or `--callgrind-out-file`, `--massif-out-file`) in a scratch
  directory the requester approved, and keep each capture short. The
  report is text in the conversation.
- Runs, all local, with no configuration change during diagnosis:
  - `top`, `free`, `uptime`, `iostat`, `vmstat`, `pidstat`, `mpstat`, `sar`
    and `dmesg`, which the quick check and the resource sweep both use.
  - `perf`: CPU profiles and scheduler data for the drill-down.
  - in-kernel tracing tools (BPF tools such as `runqlat`, `offcputime`,
    `biolatency`): run-queue, off-CPU and disk latency distributions.
  - a flame graph renderer: turns sampled stacks into a flame graph.
  - `valgrind`: call-cost or heap profiling of a single process, outside
    production.

Use this skill only on machines the requester may inspect and change. Give
no destructive examples.

## Workflow

### 1. Frame the problem before measuring

Collect, and write down, answers to these points. Ask the orchestrator for
what is missing.

- What makes the requester think there is a problem? Which number?
- Was it ever fast? When, and by what measure?
- What changed recently: code, packages, hardware, config, load pattern?
- How large is it: latency, run time or throughput, with units?
- Who else sees it: one host, one tenant, every client?
- Environment: OS and kernel version, app versions, VM or container,
  CPU and memory limits.

### 2. Quick host check

Run the short list in `references/quick-check.md`. Give every sampling tool
a finite count (for example `vmstat 1 5`), and drop any row that averages
since boot (the first `vmstat` row; use `iostat -y`). Read fault and queueing signals
first, busy percentages after. Record each resource you clear and the
numbers that clear it. Treat the result as a rough first look: the tools
sample in sequence, not at the same instant.

Memory: judge pressure from available memory and reclaim activity (scan and
steal rates, swap-in and swap-out, OOM kills, memory PSI). The free column
alone means little. Minor page faults alone do not prove paging to disk.

Load average: Linux counts tasks in uninterruptible sleep, so a high load on
idle CPUs often means disk or lock waits. Check run-queue length and disk
wait times before calling the CPUs overloaded.

### 3. Resource sweep (USE Method)

Use `references/resource-sweep.md`. List every resource you can find:
hardware, software and imposed limits. For each one check, in this order:
errors, then saturation (queueing), then utilization (busy share).

- 100 percent busy marks a bottleneck candidate. Queueing confirms it.
- Any queueing matters. A low average busy share can hide short bursts, so
  it never rules queueing out.
- A non-zero error counter that rises during the interval needs follow-up.
- A clean resource is a result. Keep it in the record with its numbers.

### 4. Thread sweep (TSA Method)

For the threads of interest, split wall time into 6 states, as in
`references/thread-sweep.md`: running on CPU, runnable but waiting for a
CPU, anonymous paging, sleeping or waiting on I/O, waiting on a lock, idle.
Compare each share with the same threads in a baseline window (the "was
it ever fast" period). Start with the state that grew most and that ties to
the symptom, then work down.

### 5. Drill into the largest contributor

Follow `references/drill-down.md`:

- Time spent running on a CPU: sample a CPU profile and draw it as a flame graph.
- Time blocked in sleep, I/O or locks: off-CPU stack sampling, then an off-CPU flame graph.
- Latency complaint: break request time into its parts.
- Request-driven services: rate, errors and duration per service
  (RED method).
- The hot path is in Rust code: hand the profile to the `rust-perf` skill
  for the code-level work.

On production, prefer kernel-side summaries (histograms, counts) to
per-event dumps, and keep the first trace of any kind below 1 second.

### 6. Prove the cause

Write the chain trigger -> mechanism -> symptom, with evidence on each link.
Keep every rejected hypothesis in the record, phrased so it can be tested.
Ask "why?" again on each link, at most 5 times. Accept the cause only when
it explains all primary evidence and removing it would stop a repeat.

### 7. Propose the cheapest working fix

Prefer, in this order: eliminate the work, cache and reuse results, do it
less often, defer it, move it to a quiet period, spread it across more
workers, and last, make each unit cheaper.

Diagnosis stays read-only. Any change (a config edit, a restart, a limit or
quota change) needs explicit approval first. Send the proposed change, its
expected effect and how to undo it to the orchestrator as a message. Then
wait. Without approval, apply nothing.

### 8. Verify with the same instruments

After an approved fix is in place, repeat the exact commands whose output
formed the first evidence. Show before and after values with units. A
deployed change is not verified until the numbers agree.

### 9. Report

Pick one of the 3 report types in `references/reports.md`. Write every date and time as an absolute value with
its time zone. List open gaps under "Known unknowns". When a permission or a
missing input ends the measurement before the cause is proven, write a triage
note from the last completed measurement step and list each unproven link
under "Known unknowns".

## Missing tools, privileges or inputs

- A tool is not installed, or you lack the rights it needs (no root for `perf` or
  tracing tools, no access to a cgroup file): add the gap to the
  known unknowns, say what it would have shown, and continue
  with the tools that work. Never skip a step without saying so.
- A resource has no measurement over the interval in question: mark it "not
  measured" or "unresolved". Never mark it cleared.
- You cannot go on safely because an input, a permission or a safety
  limit is unknown: stop and ask the orchestrator for the missing facts.

## Rules

- Every claim in a report cites the command and the output behind it.
- Errors and queueing before utilization, every time.
- Quantify every number with its unit. After a fix, give old and new values.
- Do not change settings by trial until a symptom goes away.
- Do not blame a component that another team owns without data.
- A package being installed, or a dashboard showing green, does not prove
  what is running.
- Worked examples of common patterns are in `references/worked-cases.md`.
