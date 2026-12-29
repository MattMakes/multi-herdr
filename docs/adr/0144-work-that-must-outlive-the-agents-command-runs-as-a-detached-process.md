# Work that must outlive the agent's command runs as a detached process

An agent harness ends a command by signalling its process group, and a
herdr pane ends its processes when it closes. Work that must survive
either runs detached, and the command that starts it returns at once.

A task's finish steps run this way (#160 phase 2): `horch ledger finish`
starts `horch ledger finish --run-steps` in its own process group, and the
steps' result goes to the worker as durable mail. The task-ledger watchdog
`horch ledger watch --run <id>` starts in its own session, so closing the
pane that started it does not end it, and it writes to a log file in the
ledger folder.

`horch compact` starts a detached child that does the compaction, and
waits only for a start handshake: the child must write its job file within
a start timeout. The timeout is 30 s, not the 1.5 s of the design or the
later 5 s. The child boots a process, opens the ledger and runs the
checks, and that grows with host load: 0.05 to 0.4 s with 16 parallel runs
on an 18-CPU host, 1.4 to 2.5 s with 250 busy loops added, and a fleet
gate run slowed other tests 15 times. The wait ends as soon as the job
file appears, and a child that dies is seen at once, so only a live child
that never writes the file waits the full time.

## Consequences

- The finish run file names the detached process by its pid and start
  time. Recording fails when the start time cannot be read, because the
  process could not be told apart from a later one.
- The detached finish clears its run file and the finish wait before it
  mails the result. A worker that reads the mail and runs finish again at
  once must find no detached finish still recorded.
- On Unix the finish steps run with the absolute `/bin/sh`, because a
  herdr pane's PATH may not reach a shell.
- The steps of a new run come from `--steps`, else `--verify`, else
  `HORCH_VERIFY`, else the default profile. An unparseable `HORCH_VERIFY`
  is an error, not a silent default: a default would change which checks
  gate landing without anyone noticing.
- SIGTERM ends the watchdog only between passes, never inside one. A pass
  can be in a reap, which requeues the task before it stops the agent
  (#216). The agent that ignores TERM still gets KILL after the stop
  grace, and its pane is closed. A watchdog that died at once would leave
  both alive, with the task already requeued.
- The ledger changes before the process stops in a cancel too: `horch
  ledger cancel` cancels the task and then stops the worker that held it
  (TRF-36). The cancel releases the worker from the task, so the stop that
  follows queues nothing again.
- `horch compact` reads the job file again after it sees the child's exit.
  The child may have written the file between the last read and the exit,
  and without the second read a successful start would be reported as
  failed.
- `horch compact` resolves a record's handoff file against the record's
  workdir, never against its own cwd, because it runs from another
  directory than the worker.
