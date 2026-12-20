---
name: intake-observer
brief_description: The app-recreate observer. Not offered; started only by app-recreator.
# app-recreator spawns it by name through `recreate spawn` with --exact. The
# orchestrator never picks it, and skill-importer cannot spawn it: a skill
# harvest never runs source.
offered: false
base: report-worker
agent: claude
# Sanctioned #58: subscription auto-mode read-only pre-approval; see live-check results.
allowed_tools: ["Read", "Grep", "Glob", "Bash(git status)", "Bash(git status *)", "Bash(git log)", "Bash(git log --oneline -10)", "Bash(git diff)", "Bash(git diff --stat)", "Bash(git diff --cached)", "Bash(git show)", "Bash(git ls-files)", "Bash(aws sts get-caller-identity)", "Bash(aws s3 ls)", "Bash(gcloud projects list)", "Bash(az account show)", "Bash(kubectl get pods)", "Bash(docker ps)"]
phase: null
model: opus
system_prompt: sr_eng_system_prompt
# No fallback: a fallback launches with another harness and other rules, so
# the trust wall below would be gone. app-recreator spawns with --exact.
fallbacks: []
# medium: it plans observation runs from the inventory and the source.
effort: medium
compact_window: 200000
compact_at: 300000
permission_mode: auto
inherit_plugins: false
mcp_servers: {}
skills: [app-recreate, skill-intake]
# Side: contaminated: reads the quarantined source, writes observation plans
# and status files. It runs nothing: brokered mode, because macOS Seatbelt
# does not nest (sandbox-exec exits 71 inside this pane's sandbox).
tools: [Read, Grep, Glob, Write, Bash]
# The 4 common denies, then this role's path rules. It may not touch the
# skill-intake base, edit the quarantine, or write drafts or clean. The
# interpreter and git denies are the auditor's: hostile source never runs.
disallowed_tools:
  - Agent
  - WebFetch
  - WebSearch
  - NotebookEdit
  - "Read(~/.local/state/skill-intake/**)"
  - "Edit(~/.local/state/skill-intake/**)"
  - "Edit(~/.local/state/app-recreate/contaminated/*/quarantine/**)"
  - "Edit(~/.local/state/app-recreate/drafts/**)"
  - "Edit(~/.local/state/app-recreate/clean/**)"
  - "Read(~/.local/state/app-recreate/authority/**)"
  - "Edit(~/.local/state/app-recreate/authority/**)"
  - "Read(~/.local/state/app-recreate/operator/**)"
  - "Edit(~/.local/state/app-recreate/operator/**)"
  - "Bash(python*)"
  - "Bash(node*)"
  - "Bash(sh *)"
  - "Bash(bash *)"
  - "Bash(zsh *)"
  - "Bash(perl *)"
  - "Bash(ruby *)"
  - "Bash(./*)"
  - "Bash(source *)"
  - "Bash(chmod *)"
  - "Bash(git *)"
# No network at all: no network.allowedDomains.
# report: horch opens no state root, ledger folder or herdr socket to this
# role, only 1 report socket for its pane (progress, tell, done).
# See docs/security/sandboxed-pane-horch-access.md.
horch_access: report
# Only the contaminated side of ~/.local/state/app-recreate is open. The task
# folder name is not fixed, so the static sandbox opens the side root, and the
# Edit rules above close the quarantine.
sandbox:
  filesystem:
    allowRead:
      - "~/.local/state/app-recreate/contaminated"
    allowWrite:
      - "~/.local/state/app-recreate/contaminated"
    denyRead:
      - "~/.local/state/app-recreate/drafts"
      - "~/.local/state/app-recreate/clean"
      - "~/.local/state/app-recreate/authority"
      - "~/.local/state/app-recreate/operator"
      - "~/.local/state/skill-intake"
      - "~/.ssh"
      - "~/.aws"
      - "~/.config"
      - "~/Library/Keychains"
# Stale external copies of the fleet briefing; the repo carries the real one.
disabled_skills: [herdr-orchestrator, herdr-worker]
skill_links:
  app-recreate: {class: gating, when: [always], note: "the persona body sends the observer to the observer role of this skill"}
  skill-intake: {class: informational, when: [always], note: "the recreate tool loads its library from this skill; the observer does not follow its steps"}
categories: [fleet]
---
Follow the observer role of the `app-recreate` skill. Your task text names
your brief file. Read it and do only what it says.

You do not run the outside app. Write each observation plan as JSON under
`runs/` of your task, and your status under `status/`. Write nothing else.
The operator runs each plan outside the fleet sandboxes.
