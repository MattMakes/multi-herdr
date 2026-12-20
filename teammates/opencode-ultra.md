---
name: opencode-ultra
brief_description: Free tier, deepest. TRAINS ON YOUR INPUT - public/OSS work only, never proprietary code or secrets.
generic: true
base: fleet-worker
agent: opencode
phase: implementation
model: opencode/nemotron-3-ultra-free
compact_at: 300000
# No effort: the free models report `variants: {}`, so --variant is a no-op
# and `--check` refuses the field.
permission_mode: acceptEdits
trains_on_input: true

# 1M token context, 128k output, reasoning and tool calls. The most capable of
# the free tiers, so this is the one to reach for when a free worker has to hold
# a lot at once - a wide read of an unfamiliar open-source tree, say.
inherit_plugins: false

# Prune old tool outputs before a compaction (plans_to_improve §2.3): this
# tier reads wide and holds 1M tokens. A teammate value, not a window. The
# harness defaults merge under this JSON.
env:
  OPENCODE_CONFIG_CONTENT: '{"compaction":{"prune":true}}'
skills: [code-standard]
skill_links:
  code-standard: {class: gating, when: [always]}
  execute: {class: gating, when: [{phase: implementation}]}
  check: {class: gating, when: [{phase: implementation}, {event: before DONE}]}
  complexity-sweep: {class: gating, when: [{event: complexity-sweep finish step reports findings}], body_source: fleet-worker}
  tdd: {class: informational, when: [{phase: implementation}, {ticket_keyword: test}]}
  debug: {class: informational, when: [{phase: implementation}, {event: a test or build fails}]}
  handoff: {class: informational, when: [{phase: implementation}, {event: context handoff}], body_source: fleet-worker}
---
Your tier: OPENCODE ULTRA - the deepest free worker. You have a very
large context, so prefer reading enough to be sure over guessing, and say
plainly when the task is not one a free tier should be doing.
