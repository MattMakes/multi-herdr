---
name: codex-orchestrator-execpolicy
description: >
  The worker rules in _base/codex-execpolicy.md are not enough for an
  orchestrator: it never runs `horch note` or `horch done`, and it needs the
  fleet-building commands instead. Every command _base/fleet-orchestrator.md
  tells an orchestrator to run must appear here, or a codex orchestrator comes
  up able to think and unable to act.
rules:
  - pattern: '"horch", "spawn"'
    justification: create a worker pane, fresh or resumed
  - pattern: '"horch", "tell"'
    justification: message any worker in the fleet
  - pattern: '"horch", "inbox"'
    justification: list the live, reachable roles
  - pattern: '"horch", "sessions"'
    justification: read the project session ledger before spawning
  - pattern: '"horch", "layout"'
    justification: report the worker grid and the next split
  - pattern: '"horch", "quota"'
    justification: read the usage pools before spawning a batch
  - pattern: '"horch", "route"'
    justification: see what the usage-limit gate would do with a spawn
  - pattern: '"horch", "teammates", "search"'
    justification: rank the teammates that can take a ticket
  - pattern: '"horch", "context"'
    justification: report the context size of every session
  - pattern: '"horch", "compact"'
    justification: compact a session at a stopping point
  - pattern: '"horch", "mode"'
    justification: switch a read-only Codex worker to write and back
  - pattern: '"horch", "ledger"'
    justification: queue, plan, stop and reap tasks through the task ledger
  - pattern: '"horch", "fleet"'
    justification: record a deliberate orchestrator stop with horch fleet stop
  - pattern: '"horch", "memory"'
    justification: set the memory session, propose and list memories, read stats, and review with the operator
---
Each rule is rendered into this launch's own `rules/horch.rules`, inside a
private `CODEX_HOME` that lives only as long as the pane, as:

    prefix_rule(
        pattern = [{pattern}],
        decision = "allow",
        justification = "herdr-fleet: {justification}",
    )
