# A process is named by its pid and start time, checked where it is stopped

A pid alone does not name a process. Once a process ends, the OS can give
its pid to any later program, so a pid read from a file, a heartbeat or a
lock can name a stranger. A signal to it ends the wrong program, and a
liveness check on it keeps a stale lock alive for ever. So
`crates/horch-core/src/procid.rs` identifies a process by its pid together
with its start time, every stored pid is stored with that start time, and
every signal and liveness check first confirms that the pid still has it.
The check and the stop are tied together as tightly as each OS allows, so a
pid the OS has given out again is never hit. A child the caller still holds
unreaped is safe without this: its zombie keeps the pid.

## Consequences

- The start time is opaque. It is compared for equality, never for order
  across platforms, because each OS counts it in its own unit. A platform
  with no start time falls back to "the pid exists".
- A stored pid is cast to the OS type in 1 place, which refuses 0 and values
  that would turn negative: `kill()` with those signals a process group or
  every process.
- On Linux the signal goes through a pidfd that is opened first and checked
  after, so it reaches the recorded process even if that process ends and
  its pid is given out in between. On Windows the creation time is read and
  the process is ended through 1 handle, which keeps the pid from being
  given out. macOS has no pidfd for a process that is not a child: the start
  time is checked just before `kill`, and a race needs the pid to end and be
  given out again between the 2 calls.
- Linux counts start times from a boot time in whole seconds, so a
  wall-clock start can read up to 1 s early. A check of "started at or
  before time t" therefore compares in clock ticks since boot, and treats an
  unknown start time as no match.
- On macOS the sandboxed checks read the process through the
  `kern.proc.pid` sysctl. Claude's sandbox permits that query where it
  blocks `proc_pidinfo`, also for an ancestor outside the sandbox.
- Windows has no polite stop for an arbitrary process, so a soft stop and a
  hard stop both end it at once. An open handle does not prove that a
  process runs, because a handle can outlive its process, so "running" is
  read from the exit code.
- A process group id counts as the recorded group when its leader runs with
  the recorded start time, or when the leader has ended and the group still
  has members: the OS does not give the id out again while members remain.
- A heartbeat records the job's start time beside its pid, so a pid given to
  another program is not the job: not alive, and not killed.
- The end-to-end harness and `fake-herdr` record a group leader's start time
  at `pane run` and signal the group only while it is confirmed. A kill of a
  reused group id has ended another test run, even a whole gate.
