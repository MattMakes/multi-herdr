---
name: pi
brief_description: Pi worker. Runs the local or remote model configured in your pi setup.
generic: true
base: fleet-worker
agent: pi
phase: implementation
effort: low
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
Your tier: PI - a worker running the model configured in your pi setup.
Execute what is asked within the scope of your ticket. If a task needs
another model or specialist, say so rather than struggling.
