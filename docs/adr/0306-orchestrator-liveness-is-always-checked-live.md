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
session list verifies liveness live with pane existence, pane session match,
process identity, and host boot time. An open pane that names the session is
enough for `Running`, including a pane that Herdr restored by itself after a
restart. Otherwise the recorded process id and its exact start decide; the host
boot time only explains why a process is gone or replaced. The live check
classifies each orchestrator session as `Running`, `RunningWithoutWindow`,
`Interrupted`, or `Unknown`. `Interrupted` means horch found no live process
for the session or its pane holds another session; `Unknown` means horch cannot
tell, and horch asks before it resumes.

## Consequences

- A recorded status cannot make a dead or replaced orchestrator look running.
- A pane restored by Herdr after a restart still counts as running.
- An unreadable pane list yields `Unknown`; an unreadable process identity
yields `Unknown` while the PID is alive, and `Interrupted` when it is gone.
- Each session list reads live process and pane evidence instead of trusting
  ledger rows alone.
