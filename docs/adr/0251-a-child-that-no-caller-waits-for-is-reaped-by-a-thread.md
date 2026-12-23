# A child that no caller waits for is reaped by a thread

A process that starts a child and drops the `Child` keeps it as a defunct
process after it ends. The watchdog and the mail courier run for days and start
many short children, so their defunct children can fill the process limit of
the user. Then no program on the machine starts.

`runtime::process::spawn_unattended` starts such a child. It calls
`spawn_detached` ([ADR 0065](0065-detached-children-start-a-new-session.md)),
returns the pid, and gives the `Child` to a thread that waits for it.
`spawn_detached` stays for a caller that waits itself, and for `close-pane` in
`horch done`: that child waits until its stdin closes when `horch done` exits,
and a waiting thread would close that stdin at once.

## Considered options

- Ignore `SIGCHLD` in the process: rejected. Every other caller that reads the
  exit code of a child then gets an error.
- Start the child through a second fork, so that `launchd` or `init` reaps it:
  rejected. The caller then does not know the pid, and the watchdog records it.
- Keep each `Child` in a list and check the list at the next start: rejected.
  A child stays defunct for as long as the process starts no other one.

## Consequences

- The child still starts its own session and outlives the process that started
  it. When that process ends, the thread ends with it.
- 1 thread waits for each running child. A courier that finds the lock held
  ends in milliseconds, so the threads do not add up.
- If the thread does not start, horch prints a warning and that 1 child stays
  defunct until its parent ends.
