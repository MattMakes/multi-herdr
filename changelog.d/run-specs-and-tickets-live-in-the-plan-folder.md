- A fleet now writes the spec of a run to `ai_docs/plans/<slug>/spec.md` and
  its tickets and `MAP.md` to `ai_docs/plans/<slug>/tickets/`, not to
  `docs/specs/` and `docs/tickets/`. The orchestrator, `spec-writer` and
  `ticket-writer` briefings and the `orchestrate`, `grill` and
  `game-overhaul-brief` skills name the new paths. `horch review` finds the
  slug and the target from both layouts.
