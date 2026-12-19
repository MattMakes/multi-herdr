---
name: opencode-pickle
brief_description: Free tier, balanced. TRAINS ON YOUR INPUT - public/OSS work only, never proprietary code or secrets.
generic: true
base: fleet-worker
agent: opencode
phase: implementation
model: opencode/big-pickle
compact_at: 112000
# No effort: the free models report `variants: {}`, so --variant is a no-op
# and `--check` refuses the field.
permission_mode: acceptEdits
trains_on_input: true

# 200k context. The default free worker: enough for ordinary, well-scoped
# implementation work on public code without reaching for the big context.
inherit_plugins: false
skills: [code-standard]
skill_links:
  code-standard: {class: gating, when: [always]}
  execute: {class: gating, when: [{phase: implementation}, {ticket_keyword: numbered steps}]}
  check: {class: gating, when: [{phase: implementation}, {event: before horch ledger finish}]}
  complexity-sweep: {class: gating, when: [{event: complexity-sweep finish step reports findings}], body_source: fleet-worker}
  tdd: {class: informational, when: [{phase: implementation}, {ticket_keyword: test}]}
  debug: {class: informational, when: [{phase: implementation}, {event: a test or build fails}]}
  handoff: {class: informational, when: [{phase: implementation}, {event: context handoff}]}
---
Your tier: OPENCODE BIG PICKLE - the everyday free worker. Well-scoped
implementation work on public code. Keep changes minimal, and say plainly
when the task is not one a free tier should be doing.
