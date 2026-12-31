# No force flag for a running orchestrator

## Status

Accepted.

## Context

Two orchestrators on one fleet give the same workers conflicting orders. A
convenience flag to start a second copy would make that conflict easy to cause,
and a focused existing pane already gets the operator back to the live session.

## Decision

horch provides no `--force` option to launch a second copy of a session that
it knows to be running. Picking a running session, or passing `--resume <id>`
for one, focuses its existing pane and starts no second copy. After an
`Unknown` answer the operator can still decide to resume. To end it, the
operator runs `horch fleet stop` and closes the pane; the stop record only keeps
the watchdog from starting the orchestrator again.

## Consequences

- horch starts no second copy of a session that it knows to be running.
- After an `Unknown` answer the operator can still decide to resume.
- Resuming a running session, including one that Herdr restored after a
  restart, brings the operator to its existing pane.
- `horch fleet stop` records a deliberate stop so the watchdog does not start
  the orchestrator again, and closing the pane ends it.
- Ending a running orchestrator is an explicit stop and pane close before a
  resume or takeover, with no override flag.
