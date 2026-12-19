# Compaction handoffs live under the state root

A compaction handoff file is horch runtime state, not project content. It
lives at `<state root>/handoffs/<workspace>/<role>-whats-next.md`
(`handoff_path` in `crates/horch-core/src/compaction/policy.rs`), and a
worker reads its path from `HORCH_HANDOFF`. Before, it lived in
`<project>/ai_docs/handoffs/`, where it mixed with the files of the project.
A full sandboxed Claude pane gets a write grant to its own handoff folder.

## Consequences

- For 1 release, horch still reads the old path: `horch compact` and the
  orchestrator respawn use the file in `ai_docs/handoffs/` when it is newer
  or when only it exists (`legacy_handoff_path`, `legacy_is_newer`).
- The state sweep (`horch doctor`, and the due sweep at a spawn) removes the
  handoff folder of a workspace when no live session and no incomplete worker
  holds it (`crates/horch-core/src/sweep.rs`).
- An old `ai_docs/handoffs/` folder of a project can be deleted after the
  fallback release.
