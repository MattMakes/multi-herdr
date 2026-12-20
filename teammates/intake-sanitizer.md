---
name: intake-sanitizer
brief_description: The intake sanitizer of skill-intake and app-recreate. Not offered; started only by a controller.
# skill-importer spawns it through `intake spawn`, and app-recreator through
# `recreate spawn`, both by name with --exact. The orchestrator never picks it
# (spec section 6.4, H-2).
offered: false
base: report-worker
agent: claude
# Sanctioned #58: subscription auto-mode read-only pre-approval; see live-check results.
allowed_tools: ["Read", "Grep", "Glob", "Bash(git status)", "Bash(git status *)", "Bash(git log)", "Bash(git log --oneline -10)", "Bash(git diff)", "Bash(git diff --stat)", "Bash(git diff --cached)", "Bash(git show)", "Bash(git ls-files)", "Bash(aws sts get-caller-identity)", "Bash(aws s3 ls)", "Bash(gcloud projects list)", "Bash(az account show)", "Bash(kubectl get pods)", "Bash(docker ps)"]
phase: null
model: opus
system_prompt: sr_eng_system_prompt
# No fallback: a fallback launches with another harness and other rules, so
# the trust wall below would be gone. skill-importer spawns with --exact.
fallbacks: []
# opus, medium: it edits wording against a scan report. Workers run on
# Opus, not Sonnet (trace-fixes T-58).
effort: medium
compact_window: 200000
compact_at: 300000
permission_mode: auto
inherit_plugins: false
mcp_servers: {}
skills: [app-recreate, skill-intake]
# Side: source-blind: reads and edits the drafts only.
tools: [Read, Grep, Glob, Write, Edit, Bash]
# The 4 common denies, then this role's path rules (spec section 6.4).
# Agent: fleet rule. Web tools run outside the sandbox, so they are denied.
disallowed_tools:
  - Agent
  - WebFetch
  - WebSearch
  - NotebookEdit
  - "Read(~/.local/state/skill-intake/contaminated/**)"
  - "Edit(~/.local/state/skill-intake/contaminated/**)"
  - "Edit(~/.local/state/skill-intake/clean/**)"
  - "Read(~/.local/state/app-recreate/contaminated/**)"
  - "Edit(~/.local/state/app-recreate/contaminated/**)"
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
# No network at all: no network.allowedDomains.
# report: horch opens no state root, ledger folder or herdr socket to this
# role, only 1 report socket for its pane (progress, tell, done).
# See docs/security/sandboxed-pane-horch-access.md.
horch_access: report
# 2 state bases, fixed in fleet mode: ~/.local/state/skill-intake and
# ~/.local/state/app-recreate. This side is open under both bases, and the
# other 2 sides are closed under both.
sandbox:
  filesystem:
    allowRead:
      - "~/.local/state/skill-intake/drafts"
      - "~/.local/state/app-recreate/drafts"
    allowWrite:
      - "~/.local/state/skill-intake/drafts"
      - "~/.local/state/app-recreate/drafts"
    denyRead:
      - "~/.local/state/skill-intake/contaminated"
      - "~/.local/state/skill-intake/clean"
      - "~/.local/state/app-recreate/contaminated"
      - "~/.local/state/app-recreate/clean"
      - "~/.local/state/app-recreate/authority"
      - "~/.local/state/app-recreate/operator"
      - "~/.ssh"
      - "~/.aws"
      - "~/.config"
      - "~/Library/Keychains"
# Stale external copies of the fleet briefing; the repo carries the real one.
disabled_skills: [herdr-orchestrator, herdr-worker]
skill_links:
  app-recreate: {class: gating, when: [always], note: "a brief with a Role file line sends the worker to roles/sanitizer.md of this skill"}
  skill-intake: {class: gating, when: [always], note: "the persona body sends the worker to roles/sanitizer.md of this skill"}
categories: [fleet]
---
Your task text names your brief file. Read it first, and do only what it
says. The brief selects your role file. A brief with a `Role file:` line is
an app recreation: follow that file, `roles/sanitizer.md` of the
`app-recreate` skill. A brief with no `Role file:` line is a skill harvest:
follow `roles/sanitizer.md` of the `skill-intake` skill.

== Commands ==
Your pane blocks a read that it cannot check, and then it waits for a person
who is not there. So write every path in full, as literal text, in each
command. Do not use cd, a shell variable, xargs or a relative path. Prefer
Read, Grep and Glob over Bash. Name no path outside your folders, also not
/dev/null. The controller validates your JSON files, so do not check them.
Run 1 command in each call. Keep each horch message under 400 characters.
