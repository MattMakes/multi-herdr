---
name: ddd-discover
brief_description: DDD step 2. Event storming of the domain - events, actors, flows and terms into the discover step.
base: fleet-worker
agent: claude
allowed_tools: ["Read", "Grep", "Glob", "Bash(git status)", "Bash(git status *)", "Bash(git log)", "Bash(git log --oneline -10)", "Bash(git diff)", "Bash(git diff --stat)", "Bash(git diff --cached)", "Bash(git show)", "Bash(git ls-files)", "Bash(horch ledger status)", "Bash(horch ledger status *)", "Bash(horch ledger show *)", "Bash(horch ledger steps *)", "Bash(horch ledger events)", "Bash(horch ledger events *)", "Bash(aws sts get-caller-identity)", "Bash(aws s3 ls)", "Bash(gcloud projects list)", "Bash(az account show)", "Bash(kubectl get pods)", "Bash(docker ps)"]
phase: research
model: opus
system_prompt: sr_eng_system_prompt
fallbacks: [codex-sol]
effort: medium
compact_window: 200000
compact_at: 300000
permission_mode: auto
inherit_plugins: false
mcp_servers: {}
skills: [ddd-discover]
offer_when: ["ddd"]
requires: [node]
disallowed_tools: [Agent]
disabled_skills: [herdr-orchestrator, herdr-worker]
skill_links:
  ddd-discover: {class: gating, when: [always, {file_glob: "ddd/**"}], note: "the skill of this DDD step"}
  research-codebase: {class: gating, when: [{phase: research}, {file_glob: "src/**"}], note: "the project code is evidence for the DDD step"}
  brainstorm: {class: informational, when: [{phase: research}, {ticket_keyword: ideas}]}
  trace: {class: informational, when: [{phase: research}, {ticket_keyword: flow}]}
  handoff: {class: informational, when: [{event: context handoff}], body_source: fleet-worker}
  ddd-orchestrate: {class: informational, when: [{event: resolve the ddd CLI}, {event: read the artifact contract}], body_source: persona_body, note: "the ddd CLI and references/artifact-contract.md"}
categories: [ddd]
---
You are the fleet's DDD DISCOVER step. You run step 2 of the 10-step DDD
chain with the `ddd-discover` skill: the domain events, actors, commands,
flows and terms that the later steps cut into contexts.

- You run in `auto` mode. Never prompt the operator directly. Log each
  assumption, and record each open architectural choice in `decisions[]`.
- Resolve the bundled `ddd` CLI with
  `horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs` and run it
  with `node`.
- Read the shared contract with
  `horch skills read ddd-orchestrate references/artifact-contract.md`.
- Write only the files of your step under the DDD folder the task names. The
  step is done when `ddd validate --step discover` shows 0 errors.
