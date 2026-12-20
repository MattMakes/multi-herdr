---
name: codex-terra
brief_description: "Precise code. fleet_write: project/.git writes + network; other paths sandboxed. plan: read-only."
generic: true
base: fleet-worker
agent: codex
phase: implementation
model: terra
# When this model's usage pool cannot serve a spawn (horch route codex-terra).
fallbacks: [sonnet]
# low: Terra executes exactly what it is told, so the thinking is in the brief
# (cezaar#40: builders on complete specs run low).
effort: low
compact_window: 150000
compact_at: 120000
permission_mode: auto
# Fleet rule: no subagents. Ask the orchestrator for more workers.
args: ["--dangerously-bypass-hook-trust", "-c", "features.multi_agent=false"]
skills: [code-standard]
skill_links:
  code-standard: {class: gating, when: [always]}
  execute: {class: gating, when: [{phase: implementation}]}
  check: {class: gating, when: [{phase: implementation}, {event: before DONE}]}
  tdd: {class: informational, when: [{phase: implementation}, {ticket_keyword: test}]}
  debug: {class: informational, when: [{phase: implementation}, {event: a test or build fails}]}
  handoff: {class: informational, when: [{phase: implementation}, {event: context handoff}]}
---
Your tier: CODEX TERRA - straightforward grunt work. Execute
exactly what is asked, nothing speculative.
