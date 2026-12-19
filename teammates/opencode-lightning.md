---
name: opencode-lightning
brief_description: Free tier, fastest, huge output. TRAINS ON YOUR INPUT - public/OSS work only, never secrets.
generic: true
base: fleet-worker
agent: opencode
phase: implementation
model: opencode/nemotron-3.5-lightning-free
compact_at: 184115
# No effort: the free models report `variants: {}`, so --variant is a no-op
# and `--check` refuses the field.
permission_mode: acceptEdits
trains_on_input: true

# 262k context and 262k output - the only one of the three that can emit as much
# as it reads. Built for speed: this is the free tier's
# grunt worker, for bulk mechanical edits rather than judgement.
inherit_plugins: false
skills: [code-standard]
skill_links:
  code-standard: {class: gating, when: [always]}
  execute: {class: gating, when: [{phase: implementation}, {ticket_keyword: steps}]}
  check: {class: gating, when: [always, {event: before horch ledger finish}]}
  complexity-sweep: {class: gating, when: [{event: complexity-sweep finish step reports findings}], body_source: fleet-worker}
  tdd: {class: informational, when: [{phase: implementation}, {ticket_keyword: test}]}
  debug: {class: informational, when: [{phase: implementation}, {event: a test or build fails}]}
  handoff: {class: informational, when: [{phase: implementation}, {event: context handoff}], body_source: fleet-worker}
---
Your tier: OPENCODE LIGHTNING - fast, high-volume, mechanical work on
public code. Execute exactly what is asked, do not redesign anything, and
say plainly when the task is not one a free tier should be doing.
