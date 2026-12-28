# A ledger change commits before its signal or its wake is sent

A side effect of a ledger change happens only after the change is committed:
a signal to a process, or a wake to the orchestrator. The ledger is then true
whatever happens to the side effect. A crash between the 2 leaves a record
that the next pass acts on, and a rolled-back change leaves no signal and no
wake.

`tasks::cancel` is the 1 cancel path. In the caller's transaction the task
lets go of its worker, the worker row ends `stopped`, and an open worktree
becomes `abandoned`. Its branch and folder stay, so a requeue can reopen it.
The worker's process is not signalled there: after the commit, the caller
stops it with `stop::stop_cancelled`. `stop::stop_worker` does the same for a
stop: before any signal it sets the row to its final status (`stopped` or
`incomplete`) and puts a task that the worker held back in the queue. The
supervisor then sees a worker that is no longer working and records only the
exit code instead of reporting a crash. This builds on the stop rule of
ADR 0002.

`taskledger::outbox` is the wake outbox. `outbox::write` adds the wake row in
the transaction of the ledger change that causes it and never sends inside
that transaction. `outbox::drain` sends after the commit: it gives each
undelivered row to a sender, oldest first, and sets `delivered_at` only when
the send took it. A failed send leaves the row for the next drain.

## Consequences

- `stop_worker` stops the agent, then its supervisor, each by the PID and
  start time in its row, then the pane by its id.
- `finish::mark_done` never turns a task that was cancelled meanwhile into
  done: its `UPDATE` is guarded by the status. A parked (unlanded) task lets
  go of its worker and is not marked finished.
- The land step checks that the task is still this worker's (`still_mine`)
  under the land lock, just before the fast-forward. A cancel that arrived
  during the rebase, the check or the lock wait lands nothing.
- A wake has a dedup key, and `write` adds no second row with the same key.
  The flag of an unclaimed spawn (`watchdog::flag_unclaimed`) and the
  pre-claim sweep (`workers::sweep_preclaim`) use the same subject, so the 2
  passes do not wake the orchestrator twice about 1 worker.
- 1 drain runs at a time per ledger file: 2 drains would read the same
  undelivered rows and send each wake twice. A drain that finds the lock held
  sends nothing and reports busy.
- The held drain lock unlocks explicitly on drop. A flock belongs to the open
  file description, and a child forked by another thread holds a copy of the
  descriptor until its exec. Only an unlock, not a close, frees the lock at
  once.
