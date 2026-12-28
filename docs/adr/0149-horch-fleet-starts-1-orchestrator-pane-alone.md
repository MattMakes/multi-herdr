# horch fleet starts 1 orchestrator pane alone

`horch fleet` launches the herdr-fleet workspace with 1 orchestrator pane,
alone. The orchestrator reads the roster, breaks the work down and spawns
exactly the workers it needs with `horch spawn`. Workers record progress
with `horch note` and close their own pane with `horch done` when truly
finished. Earlier versions pre-spawned a fixed 2x2 grid of idle workers.
That fixed the shape of the team before anyone knew what the work was, and
burned 4 agent sessions holding a greeting.

## Consequences

- The fleet flavor picks which agent, on which model, orchestrates. Only
  the orchestrator pane differs. The roster it spawns workers from is the
  same either way, so a Codex orchestrator still reaches for a Claude
  teammate when a task wants Claude, and a Claude one for a Codex
  teammate.
- Opus is the default flavor because it is the cheapest model that
  orchestrates well. The top tier stays 1 word away for work that needs
  it.
- A flavor names a Claude model by its alias, which tracks the latest
  release, but a Codex model by its literal slug, because the codex CLI
  has no alias mechanism.
- Every step that can fail without herdr (teammate, session id, skills,
  ledger record) runs before the workspace is created, so such a failure
  leaves nothing to close. From workspace creation on, a failure closes
  the workspace and ends the record, so a failed start leaves no orphan
  workspace or live record (#217).
- herdr closes a workspace together with its last pane. A refused pane
  launch exits at once and the workspace vanishes, so `horch fleet` checks
  that the orchestrator pane still exists before it reports a live
  workspace.
