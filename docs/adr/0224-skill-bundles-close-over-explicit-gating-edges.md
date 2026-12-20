# Skill bundles close over explicit gating edges only

A skill can depend on another skill that the teammate does not name. When a
worker's skill bundle is planned, horch follows each skill link of the logic
graph that sets `class: gating` explicitly and is not `conflicts_with`, and
adds the target skill transitively (`close_over_gating` in
`crates/horch-core/src/skills/resolution.rs`). An added skill is staged as
`Offered`: it is in the bundle, and the worker loads it only when its step
needs it. A link with no explicit class, an informational link, a disabled
skill and a plugin skill stop the closure. A default class from the edge type
does not count, so a bundle grows only where a skill author asked for it.

## Consequences

- A skill author adds `class: gating` to a link only when the target is
  required for a step of the skill.
- A workflow skill must not have a gating link to a phase skill: the graph
  check fails it, because a workflow stages its phase skills per phase.
- An added skill can change launch and skill oracles of each teammate that
  holds the source skill.
