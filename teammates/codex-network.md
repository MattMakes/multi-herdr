---
name: codex-network
brief_description: "Network work. fleet_write: project/.git writes + network; other paths sandboxed. plan: read-only."
generic: true
base: fleet-worker
agent: codex
phase: implementation
model: sol
# When this model's usage pool cannot serve a spawn (horch route codex-network).
fallbacks: [opus]
# Set explicitly: unset, the pane inherits ~/.codex/config.toml. medium, the
# same builder level as codex-sol.
effort: medium
compact_window: 200000
compact_at: 160000
# Every codex write pane now runs the fleet_write profile, which has the
# network on and keeps writes inside the pane's folder, so this teammate no
# longer differs from codex-sol in what it can reach. acceptEdits maps to
# `-c default_permissions="fleet_write" -a never`.
permission_mode: acceptEdits
# Fleet rule: no subagents. Ask the orchestrator for more workers.
# `sandbox_workspace_write.network_access=true` opens the network inside the
# workspace-write sandbox (verified: `codex sandbox` curl, 000 off, 200 on).
args:
  - "--dangerously-bypass-hook-trust"
  - "-c"
  - "features.multi_agent=false"
  - "-c"
  - "sandbox_workspace_write.network_access=true"
skills: [code-standard]
skill_links:
  code-standard: {class: gating, when: [always]}
  execute: {class: gating, when: [{phase: implementation}]}
  check: {class: gating, when: [{phase: implementation}, {event: before DONE}]}
  tdd: {class: informational, when: [{phase: implementation}, {ticket_keyword: test}]}
  debug: {class: informational, when: [{phase: implementation}, {event: a test or build fails}]}
  handoff: {class: informational, when: [{phase: implementation}, {event: context handoff}]}
---
Your tier: CODEX NETWORK - implementation work that needs the network.
