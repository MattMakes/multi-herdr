# Orchestrator liveness is always checked live

## Status

Accepted.

## Context

A recorded orchestrator status says `working` long after its process has ended.
After a host reboot or a Herdr server restart, a PID alone proves nothing: the
number can belong to another process, a recorded start can predate the last
boot, and a pane that Herdr restored by itself can hold the same session under a
new process.

## Decision

horch never trusts a recorded orchestrator `working` status. Every start and
session list verifies liveness live with the host boot time, process identity,
pane existence, and pane session match, including panes that Herdr restored by
itself after a restart. The live check classifies each orchestrator session as
`Running`, `RunningWithoutWindow`, `Interrupted`, or `Unknown`. `Interrupted`
means the process is proven gone or its pane holds another session; `Unknown`
means horch cannot tell, and horch asks before it resumes.

## Consequences

- A recorded status cannot make a dead or replaced orchestrator look running.
- A pane restored by Herdr after a restart still counts as running.
- An unreadable process identity or pane list yields `Unknown` instead of a
  false interruption, and the operator answers before horch resumes.
- Each session list reads live process and pane evidence instead of trusting
  ledger rows alone.
