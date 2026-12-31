# No force flag for a running orchestrator

## Status

Accepted.

## Context

Two orchestrators on one fleet give the same workers conflicting orders. A
convenience flag to start a second copy would make that conflict easy to cause,
and a focused existing pane already gets the operator back to the live session.

## Decision

horch provides no `--force` option to launch a second copy of a running
orchestrator session. Picking a running session, or passing `--resume <id>` for
one, focuses its existing pane and starts no second copy. The operator runs
`horch fleet stop` first to end it.

## Consequences

- Two copies of one orchestrator session never run at the same time.
- Resuming a running session, including one that Herdr restored after a
  restart, brings the operator to its existing pane.
- Ending a running orchestrator is an explicit stop before a resume or
  takeover, with no override flag.
