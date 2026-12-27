# Operator gate with default answer and timeout

An operator gate held its task until the operator answered, so a run that
nobody watched stopped at it. A `Gate` cell can now name an answer that
applies after a time: `operator (default yes after 30s): Create a video?`. The
time starts when the last blocker of the task is done. The watchdog of the run
applies the default, because the deadline is in the ledger (`task_gates`) and
the orchestrator can be busy or gone. A gate without a default has no row and
works as before.

The orchestrator does not use its question tool for such a gate. That tool
blocks the turn, so the orchestrator reads no mail, and it still waits after
the default applied. Instead the orchestrator runs
`horch ledger gate ask T-n`, prints the question and ends its turn. It records
the reply with `horch ledger gate answer T-n yes|no`.

## Consequences

- An operator answer always wins over the default, before and after the
  deadline. The default is written only while the row has no answer. Each
  change of the row and of its task is 1 immediate transaction. The command
  prints the answer that it replaced.
- `yes` queues the task. `no` cancels it and stops its worker. `no` changes
  nothing when the work is landing or done, and `yes` changes nothing when the
  run is closed. The command then gives the reason and exits 1.
- `gate ask` restarts the time 1 time, and only before the deadline. So the
  operator gets the full time after the question is on the screen, and the
  gate cannot stay open without an end.
- When a blocker opens again, the gate waits again and its time is deleted. A
  blocker that opened and ended between 2 passes of the watchdog has the same
  effect, because its end is later than the start of the gate.
- The default never applies early. It can apply late: the watchdog polls every
  2 s, and a pass that runs must end first. Times are UTC in whole seconds.
- An open gate restarts a dead watchdog at the next horch command of the
  project. When nobody runs horch, nothing restarts it.
- `horch ledger requeue` on such a gate also records `yes`.
- A ticket with `Fan-out` never uses the default. Its task is a placeholder
  that `horch ledger add-map <map> --into T-n` replaces, so its question names
  that command.
