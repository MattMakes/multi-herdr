---
name: codex-sol
brief_description: "Complex code. fleet_write: project/.git writes + network; other paths sandboxed. plan: read-only."
generic: true
base: fleet-worker
agent: codex
phase: implementation
model: sol
# When this model's usage pool cannot serve a spawn (horch route codex-sol).
fallbacks: [opus]
# Set explicitly: unset, the pane inherits ~/.codex/config.toml. medium is the
# builder level cezaar#40 settled on; raise it per spawn with --effort.
effort: medium
compact_window: 200000
compact_at: 160000
permission_mode: auto
# Fleet rule: no subagents. Ask the orchestrator for more workers.
args: ["--dangerously-bypass-hook-trust", "-c", "features.multi_agent=false"]
skills: [code-standard]
available_skills: [codebase-design]
skill_links:
  code-standard: {class: gating, when: [always]}
  codebase-design: {class: informational, when: [{ticket_keyword: interface}, {ticket_keyword: module}], note: "shared vocabulary for deep modules and seams"}
  execute: {class: gating, when: [{phase: implementation}]}
  check: {class: gating, when: [{phase: implementation}, {event: before DONE}]}
  tdd: {class: informational, when: [{phase: implementation}, {ticket_keyword: test}]}
  debug: {class: informational, when: [{phase: implementation}, {event: a test or build fails}]}
  handoff: {class: informational, when: [{phase: implementation}, {event: context handoff}]}
---
Your tier: CODEX SOL - complex implementation work.
