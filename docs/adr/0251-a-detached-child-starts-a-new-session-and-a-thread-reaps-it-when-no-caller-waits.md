# A detached child starts a new session, and a thread reaps it when no caller waits

A child that must outlive its starting pane (the judge job, the compaction
job, the grid tidy) is started by `spawn_detached` in
`crates/horch-core/src/runtime/process.rs`, in a new session (`setsid`) and
not merely a new process group. Measured against herdr 0.7.4, closing a pane
tears down its whole session. A child that only left the process group is
killed along with it, while one that called `setsid` survives.

A process that starts a child and drops the `Child` keeps it as a defunct
process after it ends. The watchdog and the mail courier run for days and
start many short children, so their defunct children can fill the process
limit of the user. Then no program on the machine starts. So a caller that
does not wait uses `spawn_unattended`: it calls `spawn_detached`, returns
the pid, and gives the `Child` to a thread that waits for it.
`spawn_detached` stays for a caller that waits itself, and for `close-pane`
in `horch done`: that child waits until its stdin closes when `horch done`
exits, and a waiting thread would close that stdin at once.

## Considered options

- Ignore `SIGCHLD` in the process: rejected. Every other caller that reads the
  exit code of a child then gets an error.
- Start the child through a second fork, so that `launchd` or `init` reaps it:
  rejected. The caller then does not know the pid, and the watchdog records it.
- Keep each `Child` in a list and check the list at the next start: rejected.
  A child stays defunct for as long as the process starts no other one.

## Consequences

- `spawn_detached` scrubs the child's environment right before the spawn
  ([ADR 0064](0064-child-processes-get-a-scrubbed-environment.md)), so no
  detached child can carry a forbidden key or a pane identity, whatever its
  caller set.
- When the starting process ends, the waiting thread ends with it, and the
  child lives on in its own session.
- 1 thread waits for each running child. A courier that finds the lock held
  ends in milliseconds, so the threads do not add up.
- If the thread does not start, horch prints a warning and that 1 child stays
  defunct until its parent ends.
- A child started in its own process group is killed by group through its
  own pid, so it must not be reaped before the kill: an unreaped pid still
  names its group.
