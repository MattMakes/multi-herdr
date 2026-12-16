# Quick host check

Run these in order. Each has a finite count or is a one-shot read. None of
them changes the system. Copy the output into your notes with a UTC
timestamp.

| Step | Command | Read first | Then |
|------|---------|------------|------|
| 1 | `uptime` | 1, 5 and 15 minute load trend | compare to CPU count |
| 2 | `dmesg -T --level=err,warn` | OOM kills, I/O errors, NIC resets, throttling notices | timestamps against the complaint |
| 3 | `vmstat 1 5` | `r` (runnable) vs CPU count, `si`/`so` (swap), `b` (blocked) | `us`/`sy`/`wa`/`st` |
| 4 | `mpstat -P ALL 1 5` | one CPU pinned while others idle | `%steal` on VMs |
| 5 | `pidstat 1 5` | which processes hold the CPU | per-process `%wait` where shown |
| 6 | `iostat -xyz 1 5` | `aqu-sz`, `r_await`/`w_await` | `%util` |
| 7 | `free -m` | `available` column | `buff/cache` size |
| 8 | `sar -n DEV 1 5` | drops, errors | rx/tx throughput against link speed |
| 9 | `sar -n ETCP,TCP 1 5` | failed connects (`atmptf/s`) and resends (`retrans/s`) | new outbound (`active/s`) and inbound (`passive/s`) connections |
| 10 | `top -b -n 1` | top consumers, zombie count | overall summary |

If `sar` is not installed, read the counters under the proc filesystem
(network device and TCP statistics) twice, a known number of seconds apart,
and compute rates. Note that the result is coarser.

## Reading the numbers

- The first `vmstat` row averages since boot. Discard it. `iostat -y`
  skips the same since-boot row.
- The tools run one after another. A spike seen by one tool can be gone when
  the next tool samples. Treat the check as approximate and confirm any
  suspect in the sweep.
- Look for faults and queueing before busy percentages. A disk at 30 percent
  utilization with a growing queue is a bigger lead than a CPU at 70 percent
  with an empty run queue.

## Memory

Memory pressure shows as:

- low `available` memory relative to the working set,
- reclaim activity: page scan and steal rates (`sar -B 1 5`), kswapd CPU
  time,
- swap traffic (`si`/`so` above zero across samples),
- OOM kills in the kernel log,
- memory pressure stall information, where the kernel exposes it.

A small `free` value with a large `available` value is normal: the kernel
uses spare memory for page cache. Minor faults map pages already in memory.
Do not report them as disk paging. Only major faults and swap-in point at
disk.

## Load average

Linux load includes tasks in uninterruptible sleep (state `D`), usually
disk or some lock waits, not only tasks that want a CPU. So a load of 22 on
8 cores with idle CPUs does not mean CPU overload. Check:

1. `vmstat` column `r` against the CPU count: CPU queueing.
2. `vmstat` column `b`, and the `S` column of `top -b -n 1` for tasks in
   state `D`: tasks stuck in uninterruptible wait.
3. `iostat -xyz 1 5` `r_await`, `w_await` and `aqu-sz`: disk queueing.

## Recording cleared resources

For each resource write one line: name, verdict, numbers, command. For
example: `CPU: cleared. vmstat r=1-2 on 16 CPUs, idle 85-90%. (vmstat 1 5)`.
A resource you did not sample over the problem window is "not measured",
never "cleared".
