# Operator gate with default answer and timeout

An operator gate held its task until the operator answered, so a run that
nobody watched stopped at it. A `Gate` cell can now name an answer that
applies after a time: `operator (default yes after 30s): Create a video?`. The
time starts when the last blocker of the task is done. The deadline is in the
ledger and the watchdog applies the default, because the orchestrator can be
busy or gone. A gate without a default works as before.

The orchestrator does not use its question tool for such a gate. That tool
blocks the turn, so the orchestrator reads no mail, and it still waits after
the default applied. Instead it runs `horch ledger gate ask T-n`, prints the
question, ends its turn, and records the reply with
`horch ledger gate answer T-n yes|no`.

## Consequences

- An answer of the operator always wins over the default, before and after the
  deadline.
- `yes` queues the task. `no` cancels it and stops its worker. An answer that
  cannot act any more (the work lands or is done, the run is closed) changes
  nothing and exits 1 with the reason.
- `gate ask` restarts the time 1 time, and only before the deadline. So the
  operator gets the full time after the question is on the screen, and the gate
  cannot stay open without an end.
- When a blocker opens again, the gate waits again and its time is deleted.
- The default never applies early. It can apply late by 1 watchdog pass.
- An open gate restarts a dead watchdog at the next horch command of the
  project. When nobody runs horch, nothing restarts it.
- A ticket with `Fan-out` never uses the default. Its task is a placeholder
  that `horch ledger add-map <map> --into T-n` replaces
  ([ADR 0286](0286-fan-out-phases-expand-with-add-map-into.md)).
