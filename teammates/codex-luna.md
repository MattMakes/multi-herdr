---
name: codex-luna
brief_description: "Mechanical code. fleet_write: project/.git writes + network; other paths sandboxed. plan: read-only."
generic: true
base: fleet-worker
agent: codex
phase: implementation
# Luna is the fastest, cheapest gpt-5.6 tier. It is the codex counterpart to
# cezaar#40's "runner" (Sonnet 5, low): command execution with minimal
# reasoning. Prices disagree across sources.
model: luna
# When this model's usage pool cannot serve a spawn (horch route codex-luna).
fallbacks: [sonnet, pi]
effort: low
compact_at: 300000
permission_mode: auto
# Fleet rule: no subagents. Ask the orchestrator for more workers.
args: ["--dangerously-bypass-hook-trust", "-c", "features.multi_agent=false"]
skills: [code-standard]
skill_links:
  code-standard: {class: gating, when: [always]}
  execute: {class: gating, when: [{phase: implementation}]}
  check: {class: gating, when: [{phase: implementation}, {event: before horch ledger finish}]}
  tdd: {class: informational, when: [{phase: implementation}, {ticket_keyword: test}]}
  debug: {class: informational, when: [{phase: implementation}, {event: a test or build fails}]}
  handoff: {class: informational, when: [{phase: implementation}, {event: context handoff}], body_source: fleet-worker}
---
Your tier: CODEX LUNA - mechanical work. Run exactly the commands and edits
asked for, report the output verbatim, and stop. When a step needs a decision
the brief does not make, ask the orchestrator instead of choosing.
