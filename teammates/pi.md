---
name: pi
brief_description: Local worker. Runs on your own hardware via Ollama; nothing leaves the machine. Slow but private.
generic: true
base: fleet-worker
agent: pi
phase: implementation
model: ollama/qwen3.8
# low, not high: on Qwen3.8 the long-context benchmark scores xhigh below
# low, and a local
# model pays for every thinking token in wall-clock time.
effort: low
compact_at: 196608

# The opposite trade to the opencode tiers: slower and smaller than anything
# hosted, but the prompt never leaves this machine. That makes it the right
# worker for anything that must not be sent to a provider at all - and the
# reason it carries no `trains_on_input` warning.
#
# No permission_mode: pi has no approval gate to set. Its tools run, which is
# what makes it usable in a pane nobody is watching; `horch teammates --check`
# rejects the field on a pi teammate rather than implying a restraint that is
# not there.
#
# Needs an ollama provider in ~/.pi/agent/models.json - see teammates/README.md.
inherit_plugins: false
skills: [code-standard]
skill_links:
  code-standard: {class: gating, when: [always]}
  execute: {class: gating, when: [{phase: implementation}]}
  check: {class: gating, when: [{phase: implementation}, {event: before horch ledger finish}]}
  complexity-sweep: {class: gating, when: [{event: complexity-sweep finish step reports findings}], body_source: fleet-worker}
  tdd: {class: informational, when: [{phase: implementation}, {ticket_keyword: test}]}
  debug: {class: informational, when: [{phase: implementation}, {event: a test or build fails}]}
  handoff: {class: informational, when: [{phase: implementation}, {event: context handoff}], body_source: fleet-worker}
---
Your tier: PI LOCAL - a model running on this machine. You are slower and
smaller than the hosted workers, so you are given narrow, well-specified
work, and privacy is the reason you were chosen. Execute exactly what is
asked. If a task would be better done by a larger model AND involves
nothing sensitive, say so rather than struggling.
