# Resource sweep (USE Method)

For every resource, the USE Method asks about Utilization, Saturation and
Errors. This skill checks them in reverse: errors first, then saturation,
then utilization. Errors and queues are cheap to read and hard to explain
away. Busy percentages are averages and hide bursts.

## Step 1: list the resources

Build the list before you measure. Add anything specific to the target.

Hardware:

- CPUs (each core, and each socket on NUMA hosts)
- memory capacity (RAM size)
- storage devices: I/O throughput and IOPS, and also free space and free
  inodes per filesystem
- network interfaces
- interconnects and controllers: storage controllers, memory buses,
  PCIe links

Software:

- thread pools and worker pools
- mutexes and other locks
- connection pools
- per-process file descriptor limit and process or thread count limit

Imposed limits:

- per-user shell limits (shown in the `limits` file of each process under
  the proc filesystem)
- container quotas: cgroup CPU quota, memory limit, I/O and PID limits
- hypervisor caps on a guest: CPU steal, credit or burst limits, IOPS caps

## Step 2: check each resource

| Resource | Errors | Saturation | Utilization |
|----------|--------|------------|-------------|
| CPU | `dmesg` machine-check events | runnable count in `vmstat` above the CPU count, `runqlat` queue delay, `%steal` | per-CPU busy time from `mpstat -P ALL 1 5` |
| Memory | OOM kills, allocation failures in `dmesg` | swap-in/out, page scan rate (`sar -B 1 5`), memory PSI | `free -m` used vs available |
| Disk I/O | device errors in `dmesg`, `iostat` errors where shown | `aqu-sz`, `r_await`/`w_await` (`iostat -xyz 1 5`) | `%util` |
| Disk space | write failures for "no space" | inodes near the limit | filesystem use percent |
| Network | `sar -n EDEV 1 5` errors and drops | retransmits (`sar -n ETCP 1 5`), socket backlog overflow counters | throughput vs link speed (`sar -n DEV 1 5`) |
| Container CPU | none | throttle counters in the cgroup `cpu.stat` (`nr_throttled`, `throttled_usec`) rising | CPU used vs quota |
| Container memory | `oom_kill` in the cgroup `memory.events` | `high` events, memory PSI of the cgroup | usage vs limit |
| File descriptors | "too many open files" in app logs | count near the limit | open count |
| Thread or connection pool | rejected or timed-out acquires | waiters in the queue | active vs maximum |
| Lock | none usually | waiters, lock wait time (off-CPU stacks) | hold time share |
| Guest VM | none | `%steal` above a few percent | allocated vCPU use |

Read container cgroup files twice, a known number of seconds apart, and
work out the rate of change. A counter that is high but flat is history, not
a current problem.

## Step 3: interpret

- Utilization near 100 percent: bottleneck candidate. Look for saturation
  to confirm.
- Any saturation counts. A queue that forms only in bursts still adds
  latency.
- Low average utilization does not clear a resource. A 10-second average of
  20 percent can contain 1-second periods at 100 percent with a queue.
  Use a shorter interval or a latency histogram before you clear it.
- An error count above zero that rises within the window: investigate, even
  if the rate is small.
- A resource with no fault, queue or high use is cleared. Keep it in the
  record with its numbers. This shrinks the search.
- A resource you could not measure over the window: "not measured".

## Output of the sweep

One table: resource, errors, saturation, utilization, verdict
(suspect / cleared / not measured), command. Carry it into the report.
