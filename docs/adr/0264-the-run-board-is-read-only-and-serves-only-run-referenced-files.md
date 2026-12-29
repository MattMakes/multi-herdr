# The run board is read-only and serves only files that the run names

The Runs view of the telemetry page shows the task-ledger records of a run, and
lets the operator read the tickets, specs, handoffs and reports behind them.
Every `/api/runs*` route is a `GET` that opens the task ledger read-only and
reads it, and the allowed files, at request time. Nothing of a trail, a `DONE`
summary or a file is copied into the telemetry store, so TEL-11 holds: that
store still has no content. Any other method on these routes answers 405.
`POST /api/focus` ([ADR 0210](0210-the-collector-focuses-a-pane-only-when-the-operator-clicks-jump.md))
stays the only action that the board starts on the machine.

The file route has a positive allowlist built from the rows of the run: ticket,
spec, handoff and report paths. A denylist applies also to a path that a row
names: transcripts, spawn prompts and briefs, pane screens, a path that leaves
the allowed roots through `..` or a symlink, a non-regular file and a binary
file. A transcript or a screen holds agent turns, which the page never shows.

## Consequences

- To act on a run (answer, requeue, cancel, spawn) the operator uses the
  terminal. A button that writes to the task ledger needs a new decision.
- A file that no row of the run names is not readable, also when it is in the
  project.
- A ticket whose file moved is served from `ticket_snapshot` in the task
  ledger.
- A new kind of run file needs a row in the task ledger before the route can
  serve it.
