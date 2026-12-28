---
# ─── identity ────────────────────────────────────────────────────────────────
# `name` must equal the filename without .md. It is the id used by
# `horch spawn <name>`, stored in the ledger, and shown in `horch inbox`.
name: my-teammate

# THE ONLY FIELD THE ORCHESTRATOR READS WHEN CHOOSING A TEAMMATE.
# One line, <= 120 characters. Every teammate's brief_description is
# concatenated into the orchestrator's briefing, so this is a direct tax on the
# orchestrator's context: N teammates = N lines it carries for the whole run.
# Write it as a selection cue ("when would I reach for this?"), not a résumé.
brief_description: One line, <=120 chars, describing when to pick this teammate.

# true for the fallbacks (sonnet, opus, codex-sol, codex-terra).
# Specialists leave this out. The roster renders specialists first, generics
# second, so the orchestrator reads "match, else fall back".
generic: false

# false = loaded and spawnable by name, but never offered in the roster.
# For fixtures and machinery (see smoke.md), so they cost the orchestrator
# nothing. Distinct from a leading `_`, which means "not parsed at all".
offered: true

# Name globs (`*` and `?`, case-sensitive). When set, the orchestrator is
# offered this teammate only when the fleet's project has a matching file or
# directory at the top level or one level down; any one match is enough.
# `horch spawn <name>` still works in any project. Leave it out (the default)
# and the teammate is offered everywhere. For domain teammates, e.g.
#   offer_when: ["*.uproject"]
#   offer_when: ["*.xcodeproj", "*.xcworkspace", "Package.swift"]
offer_when: []

# Host tools this teammate cannot work without. `horch doctor` checks each one
# when the project is offered this teammate. Values: xcode (`xcodebuild` on
# PATH, with `sudo xcodebuild -runFirstLaunch` done), blender (`blender` on
# PATH or `BLENDER_PATH`, and `blender --version` runs), godot (`GODOT_PATH`,
# `godot` on PATH, or /Applications/Godot.app on macOS, and `godot --version`
# reports 4.3 or later), git-lfs (`git lfs version` runs with `HORCH_GIT_BIN`
# or `git` on PATH; in a project with a `*.uproject`, `.gitattributes` also
# needs a `filter=lfs` rule for `*.uasset`).
requires: []

# ─── inherited base prompt ───────────────────────────────────────────────────
# Names a file in _base/. The base carries the orchestrator-facing protocol -
# horch tell / horch note / horch done, the blocked-and-wait rule, the
# lifecycle. Every teammate inherits it so no persona can accidentally omit
# the only channel the worker has. The persona below is substituted into the
# base at {persona}; the task/resume paragraph at {task_briefing}.
base: fleet-worker

# ─── which CLI, which model ──────────────────────────────────────────────────
# agent: claude | codex | opencode | pi | prime | antigravity | none
#   ("none" = the smoke fake, spends no tokens)
# Session handling is DERIVED from agent and is not configurable here:
#   claude   -> horch mints the session id, passes --session-id / --resume
#   pi       -> same, via pi's --session-id ("create it if missing")
#   codex    -> codex mints its own id, horch harvests it from the rollout file
#   opencode -> harvested from `opencode session list --format json`
#   prime    -> no --session-id at all; horch gives it a --session-dir it owns
#               and reads back the session that appears there
#   antigravity -> agy mints its own id; horch reads it back from
#               ~/.gemini/antigravity-cli/cache/last_conversations.json
agent: claude

# claude:   a family alias (sonnet | opus) so it tracks the latest.
# codex:    a family alias (sol | terra | luna | astra), or a pinned gpt-* slug.
# opencode: provider/model, e.g. opencode/big-pickle. `opencode models` lists
#           them; the `opencode/...` provider is the free tier.
# pi/prime: provider/model too, e.g. ollama/qwen3.8 or anthropic/claude-*.
# Not fable, and not gpt-6-astra: only the orchestrator and the 2 code-defined
# creative seats may use those tiers. A seat starts only by its exact name;
# routers, planners, fallbacks and competitions never choose it. Adding a file
# cannot grant another seat. Reach for opus or codex-sol instead.
model: opus

# ─── usage limits ────────────────────────────────────────────────────────────
# Teammates whose LAUNCH settings (agent, model, args, env, ...) a spawn
# borrows when this teammate's usage pool is exhausted, broken or cooling -
# or tight while a fallback has twice the headroom. This teammate's persona,
# base, phase and skills stay. First usable entry wins; a fallback's own
# fallbacks are never followed. Each must run on a different pool, and never
# on a trains-on-input (opencode) teammate. `horch route <name>` shows what a
# spawn would do right now.
fallbacks: []

# claude   -> `--effort <level>`   (low | medium | high | xhigh | max)
#             Not on a claude-haiku-4-* id: Haiku 4 has no effort setting.
# codex    -> `-c model_reasoning_effort="<level>"`
#             (none | low | medium | high | xhigh | max). Never `minimal` (an
#             API error on gpt-5.6) or `ultra` (fans out, multiplies spend).
#             REQUIRED on an offered codex teammate: unset, the pane inherits
#             the operator's ~/.codex/config.toml.
# opencode -> the build agent's `variant`, via OPENCODE_CONFIG_CONTENT
#             (the TUI has no --variant flag). Only for models that define
#             variants; the free `opencode/*` models have none, and `--check`
#             refuses the field there.
# pi/prime -> `--thinking <level>` (off | minimal | low | medium | high | xhigh | max)
# Same field, different mechanism per agent, and `horch teammates --check`
# validates it per agent. `horch spawn --effort` overrides it for one spawn.
# Levels are not comparable across vendors: "high" on codex is not "high" on
# claude.
effort: medium

# ─── compaction amounts per teammate ────────────────────────────────────────
# compact_at: horch's watch base. horch watches the lower of it and 80% of the
#   native trigger, and at that token count asks the teammate to hand off and
#   compact (`horch context`, `horch compact`, the `horch note` warning).
#   50000 to 1000000. REQUIRED on a harness horch watches (not antigravity):
#   `horch teammates --check` fails a built-in file without it.
# compact_window: the harness's own auto-compact setting, when the operator's
#   files set none: Claude CLAUDE_CODE_AUTO_COMPACT_WINDOW, Codex
#   model_auto_compact_token_limit, Prime contextWindow. Not for opencode or
#   antigravity (no lever). Never in `env:`, `settings:` or `args:`.
# Native window, first match wins: the operator's own setting, this
#   compact_window, `windows` of _base/context-windows.md, the harness default.
# `--check` fails a window that leaves under 20000 tokens between the
#   threshold and the native trigger. `horch context --windows` shows each value
#   and its source. An operator overlay in ~/.config/horch/teammates/<name>.md
#   replaces this whole entry, so copy these 2 lines into it.
compact_window: 200000  # the fleet window for claude/opus
compact_at: 300000

# claude only. Sets CLAUDE_CODE_SUBAGENT_MODEL, i.e. the model this teammate's
# OWN subagents run on. Only worth setting when the teammate delegates heavily
# (see staff-engineer.md). Ignored for codex.
subagent_model:

# ─── skills ──────────────────────────────────────────────────────────────────
# phase selects a portable repo-owned catalog on every harness that exposes
# skills (not antigravity: agy has no skills-dir switch).
# Values: research | plan | implementation | validation. null means no catalog.
# `horch spawn --phase` overrides this; resume keeps its recorded phase.
# skills adds named bundled skills to the phase catalog. Bodies load on demand.
# plugin_dirs is a separate Claude-only extension for custom operator plugins.
phase: null
plugin_dirs: []
skills: []

# available_skills offers further catalog skills by NAME ONLY: each one is
# materialized with the launch and named under "Also available" in the
# briefing, without its description. Use it for a related skill that is worth
# one name in the briefing, not a full description. The harness still lists
# every materialized skill's description in its own skill list, so keep the
# list short. A name in both skills and available_skills fails --check.
available_skills: []

# skills_when adds catalog skills from project facts: a name glob (the same
# entry names and rules as offer_when) maps to skills that join `skills` for a
# launch in a project with a match. The ledger records them like any other
# expected skill. Each skill must exist in the catalog, and a skill already in
# skills fails --check. For a C# Godot project, e.g.
#   skills_when: {"*.csproj": [godot-csharp-godot, godot-csharp-signals]}
skills_when: {}

# skill_links states when this teammate uses each skill, for the skill graph.
# It changes no launch: skills, phase and skills_when still pick the skills.
# Each key is a skill id. Each entry has these fields:
# - class: gating or informational.
# - when: a non-empty list of predicates. A predicate is `always`, or
#   1 of {file_glob: <glob>}, {ticket_keyword: <word>},
#   {phase: <phase>}, {event: <name>}.
# - body_source: where the prose tells the worker to read the skill, for
#   example persona_body or a base name such as fleet-worker. A harness
#   that loads no skills (antigravity) needs it on every entry.
# - note: a short reason.
# An unknown key fails parsing. An empty when fails --check. For example:
#   skill_links:
#     tdd: {class: gating, when: [{phase: implementation}]}
#     audio-review: {when: [always], body_source: persona_body}
skill_links: {}

# categories names the work areas of this teammate. Each value is 1 of:
# godot, unreal, blender, apple, video, ddd, rust, backend, web, design, art,
# game-design, audio, product, fleet, general. An unknown value fails parsing.
# A teammate that is not generic needs 1 or 2 different values; a generic
# teammate writes no categories line. horch teammates --check enforces both.
categories: []

# hooks runs a check before or after an action, on every harness. Each key is
# an event. Each value is a list, and the list runs in order. An entry has
# exactly 1 of these:
# - use: the id of a built-in hook: turn-gate, keep-landed-work,
#   check-ran-tests or rust-format.
# - run: a command as a list of words. No shell reads it. It also needs an id.
#   A relative word with a `/` is a path from the folder of this file.
# Events: pre_tool, post_tool, turn_end, post_claim, pre_finish, post_check,
# post_finish, pre_done.
# Other fields:
# - match: only for pre_tool and post_tool. tool: shell, edit, read, mcp or
#   other. command: a glob for the shell command. path: a glob for the file.
# - on_fail: block or warn. Default: the default of the built-in, and warn
#   for run. post_tool, post_claim, post_check and post_finish take only warn.
# - timeout_s: 1 to 10 for pre_tool, post_tool and turn_end (default 5),
#   1 to 300 for the other events (default 60).
# - skip: a reason. It turns off the hook with this id from an earlier level.
#   Name the hook with use or id, and give no other field.
# Merge order: base, teammate, workflow, phase. A later entry with the same
# event and id replaces the whole earlier entry. New ids go to the end.
# An unknown key, event, field or id fails parsing. So does the same id 2
# times in 1 event, and a run hook with the id of a built-in. run is valid
# only in ~/.config/horch/teammates, and never with sandbox or
# horch_access: report. A line that only repeats the base fails --check.
#   hooks:
#     pre_finish:
#       - {use: rust-format, on_fail: warn}
#       - {id: tickets-parse, run: [./check-tickets.sh], timeout_s: 30}
#     post_check:
#       - {use: check-ran-tests, skip: "this teammate runs no tests"}
#     turn_end:
#       - {use: turn-gate}
hooks: {}

# operator_skills copies skills from a directory on the operator's machine
# into the launch bundle, on every harness that exposes skills. They are
# never compiled in and never copied into this repo. Example, for skills that
# `xcrun agent skills export` wrote:
#   operator_skills:
#     dir: ~/.agents/skills
#     names: [swiftui-whats-new-27, test-modernizer]
# - `~/` expands against the launch's home.
# - Each name must be <dir>/<name>/SKILL.md, with a matching `name:`.
# - They are EXPECTED skills, named with their descriptions, like skills:.
# - A name that is also a bundled or marketplace skill fails: one bundle
#   directory cannot hold both.
# - A subagent skill (device-interaction, or a body that says "SUBAGENT
#   skill" or "Agent tool") fails: fleet panes start no subagents.
# - Launch copies each directory and checks the copy's digest.
# `horch teammates --check` fails on a missing dir or name.
operator_skills: null

# claude only. claude.ai-synced skills are off in every fleet pane; set
# `inherit_claudeai_skills: true` to keep them. (horch puts
# syncClaudeAiSkills: false in its --settings overlay; that hides the
# anthropic-skills:<name> entries for this session only and moves nothing.)
# disabled_skills switches further skills off by name, e.g. ["dev-prime"],
# as skillOverrides "off" entries. Settings merge per key, so the operator's
# own skillOverrides still apply. This hides a ~/.claude/skills entry
# (verified against Claude Code 2.1.278). It does NOT hide a plugin skill:
# Claude Code 2.1.289 ignores a skillOverrides entry such as
# "herdr:herdr-worker" from --settings. To hide a plugin's skills, set
# `inherit_plugins: false` (horch writes enabledPlugins, "<plugin>@<marketplace>":
# false), or load a filtered copy with `plugin_skills` below.
# The bundled Claude teammates use it for one thing: the operator's stale
# herdr-orchestrator and herdr-worker skills, whose descriptions trigger on
# "herdr" and "horch" and whose content predates this horch CLI. The repo
# carries the real briefing in teammates/_base/, so those copies only mislead
# a pane. A plugin's copy keeps its plugin prefix and is a different name;
# a skillOverrides entry cannot switch it off on 2.1.289. Use
# inherit_plugins: false, or plugin_skills.
inherit_claudeai_skills: false
disabled_skills: []

# claude only. Plugins whose NAMED skills this teammate is expected to use:
#   plugin_skills:
#     code: [review-git-changes, complexity-sweep]
# - The named skills go into the worker's briefing, each with its SKILL.md
#   description, as skills it is expected to use. (The bundled `skills:` above
#   get the same treatment.) A bare list of names reads as optional.
# - The pane loads a filtered copy of the plugin from its skills bundle
#   (--plugin-dir): the named skills, no other skill and no command. Its
#   agents, hooks, MCP servers and scripts stay. The installed original goes
#   off for this session and the copy goes on, even with inherit_plugins:
#   false. So a marketplace plugin that ships twenty skills exposes only the
#   two this role should use. (Claude Code 2.1.289 ignores skillOverrides for
#   a plugin skill, so horch switches the plugin off with enabledPlugins and
#   loads this copy instead.)
# - The plugin is found in plugin_dirs first, then in the operator's
#   ~/.claude/plugins/installed_plugins.json.
# `horch teammates --check` fails on an unknown plugin or skill, and when the
# teammate has neither a phase nor skills (the briefing could not name them).
plugin_skills: {}

# claude only, orchestrator only. Starts Claude's Remote Control bridge, as
# `remoteControlAtStartup: true` in the --settings overlay. Every other claude
# pane gets the key set to false, so an operator or org default cannot turn it
# on in a worker. `horch teammates --check` fails a non-orchestrator that sets
# it.
remote_control: false

# claude or codex, orchestrator only. Starts `horch channel serve` as the
# pane's MCP server. Worker reports use the relay while it is live, and
# `horch tell` falls back to terminal text injection when it is down.
# `horch teammates --check` fails a non-orchestrator that sets it.
worker_channel: false

# ─── startup mode ────────────────────────────────────────────────────────────
# How much the teammate may do without asking. Unset = inherit the operator's
# settings, which for a worker in an unwatched pane usually means it stops on
# the first prompt nobody is there to answer. Be explicit.
#
# claude -> --permission-mode <value>
#           acceptEdits | auto | bypassPermissions | manual | dontAsk | plan
# codex  -> no single equivalent; mapped onto its sandbox + approval flags:
#           plan               -c default_permissions=":read-only"
#                              -a on-request
#           acceptEdits, auto  -c default_permissions="fleet_write" -a never:
#                              the start folder writable (.git too), the
#                              rest read-only, network on (README, Codex)
#           bypassPermissions  --dangerously-bypass-approvals-and-sandbox
#           Every mode adds --search. When args set their own sandbox (-s),
#           plan and the write modes fall back to -s read-only/workspace-write.
#           manual, dontAsk    no equivalent -> load-time error
permission_mode: acceptEdits

# ─── tools ───────────────────────────────────────────────────────────────────
# Claude only. Codex has no per-tool control, so setting any of these on an
# agent: codex teammate is a load-time error; use `args` and its sandbox flags.
#
# tools             -> --tools: THE AVAILABLE SET, replacing the default.
#                      omit the key   = do not pass the flag (default set)
#                      ["default"]    = --tools default (everything)
#                      [] (empty)     = --tools "" (nothing)
#                      ["Read","Bash"]= exactly those
# allowed_tools     -> --allowedTools: pre-approved, no permission prompt.
#                      Supports patterns: "Bash(git *)".
# disallowed_tools  -> --disallowedTools: denied outright. On claude 2.1.278
#                      this takes the tool out of the session's tool set; it is
#                      not a permission prompt.
#
# FLEET RULE: no pane spawns subagents. A subagent's work never reaches the
# ledger or the grid, and splitting the work is the orchestrator's decision. A
# worker that needs more hands sends `QUESTION:` to the orchestrator instead.
# So every `agent: claude` teammate the orchestrator can spawn, and the
# orchestrator itself, carries `disallowed_tools: [Agent]`, and
# `horch teammates --check` fails one that does not. `Agent` is the only
# subagent tool name on this version; `Task` does not exist.
#
# allow_subagents -> true waives that check for this one teammate. Nothing
#   shipped sets it. It denies nothing by itself: it only stops `--check`
#   asking for the deny, so a waived teammate really can spawn subagents.
#
# Other harnesses carry the same rule through their own switch. Codex uses
# `args: ["-c", "features.multi_agent=false"]`.
tools:
allowed_tools: []
disallowed_tools: [Agent]
allow_subagents: false

# ─── starting clean: plugins, skills, MCP ────────────────────────────────────
# A fresh `claude` inherits everything the operator has installed globally:
# every enabled plugin, every skill, every MCP server. For a worker with one
# narrow job that is context bloat - and it is also where a persona gets
# overruled, because an installed skill arrives as an instruction and wins.
#
# The principle: keep the operator's settings.json, which is already tuned
# for token economy (disableWorkflows, disableBundledSkills, statusLine...),
# and subtract only the two things a fleet worker has no use for.
#
# inherit_plugins -> false switches the operator's globally-enabled plugins
#   OFF for this session, by name, via a --settings override. Nothing else in
#   settings.json changes. plugin_dirs then adds back only what is needed.
#   Measured on this machine: ddd ~3.2k tokens always-on, herdr ~485,
#   code ~450. Loading a 20-skill plugin to use two of its skills is the
#   exact bloat this field exists to avoid.
#   A file for opencode, pi or prime outside ~/.config/horch/teammates must
#   say false (see "escape hatches").
#
# mcp_servers -> see below. Empty means zero MCP servers.
#
# disable_skills -> --disable-slash-commands. Despite the help text ("Disable
#   all skills") this is the whole slash-command dispatcher: it also removes
#   the BUILT-IN /context, /config, /help, and there is no allowlist. Nothing
#   shipped sets it. Never combine it with phase, skills, or plugin_dirs; `--check` rejects
#   that combination.
inherit_plugins: true
disable_skills: false

# setting_sources -> --setting-sources <list>. Which of the operator's settings
#   files load: user, project, local. Omit = all of them. [] = NONE.
#   This is the blunt instrument. It also drops disableWorkflows,
#   disableBundledSkills and the rest of the operator's tuning, so it usually
#   costs MORE context than it saves. Only the status line survives it (horch
#   re-injects statusLine via --settings). Prefer inherit_plugins.
setting_sources:

# settings -> --settings <path>. Your own settings file. Replaces horch's
# --settings overlay entirely (the plugin switch-off, the skill switches and
# the statusLine passthrough), so it has to carry those itself; --check
# insists on statusLine. A teammate with a phase or skills is the exception:
# the skill bundle merges horch's switches into this file.
settings:

# sandbox -> the `sandbox` object of Claude's settings, put in the --settings
#   overlay (code.claude.com/docs/en/settings-reference, "Sandbox settings").
#   Claude only. The OS (Seatbelt on macOS, bubblewrap on Linux) holds every
#   Bash command and its children to it, so `sh -c` or `unset` cannot step
#   out. Omit = no sandbox. When set, horch always adds enabled: true,
#   failIfUnavailable: true, allowUnsandboxedCommands: false,
#   network.strictAllowlist: true and
#   permissions.blockReadsOutsideWorkingDirectories: true (the Read tool is
#   outside the sandbox, and this key closes the home directory to it and
#   to Bash). Re-open paths with filesystem.allowRead. horch also makes
#   each filesystem.allowRead and allowWrite path (~ expanded) a working
#   directory (permissions.additionalDirectories), so the Read tool reads
#   it and a Bash command that names it runs with no prompt. A working
#   directory is open to Edit and Write, so horch adds an Edit(//<path>/**)
#   deny rule for a path in allowRead and not in allowWrite. A deny rule
#   for a path in that list still wins. Claude Code always denies sandboxed
#   writes under ~/.claude/{skills,hooks,plugins,agents,commands,...},
#   whatever allowWrite says (ticket 43). With horch_access:
#   full (below), horch also adds its own state root and task ledger folder to
#   filesystem.allowRead, and 1 Unix socket of this pane to
#   network.allowUnixSockets, from the roots it resolves at launch. The pane
#   does not write the ledger, the mail or a session record: `horch tell`,
#   `horch done`, `horch ledger` and `horch spawn` go through that socket, and
#   the unsandboxed `horch worker` parent runs them (ADR 0275). .git and
#   .worktrees of the project are closed to writes. For
#   `horch spawn`, horch opens $HORCH_TEAMMATES_DIR and
#   ~/.config/horch/teammates, when they exist, to read only: allowRead, a
#   working directory, denyWrite and an Edit(//<path>/**) deny. Do not
#   list those machine paths here. The launch refuses a
#   host that cannot sandbox. `horch teammates --check` fails a non-claude
#   agent, a settings file, a value against a forced key, excludedCommands
#   and filesystem.disabled. See app-release-preparer.md.
sandbox:

# horch_access -> what a sandboxed pane may reach of horch itself.
#   full (default) = the paths above: each horch command of the worker
#                    briefing works in the pane, and `horch spawn --exact`
#                    when spawn_only names a teammate.
#   report         = none of those paths. horch opens 1 Unix socket for this
#                    pane only (<state root>/report/<record id>.sock), which
#                    the unsandboxed `horch worker` parent serves, and sets
#                    HORCH_REPORT_SOCKET. In the pane only `horch ledger
#                    progress`, `horch tell <report target>` (the
#                    orchestrator), `horch message <file>` and `horch done`
#                    work; horch refuses every other command. The parent sets the role and record, not
#                    the pane. For a role that reads hostile text (see
#                    intake-auditor.md and
#                    docs/security/sandboxed-pane-horch-access.md).
#   `horch teammates --check` fails report without a sandbox: block.
horch_access: full

# spawn_only -> the teammates a pane of this teammate may `horch spawn`.
#   Omit or []    = no limit, except in a pane with sandbox: it spawns
#                   nothing.
#   ["intake-*"]  = name globs (`*` any run, `?` 1 character). `horch spawn`
#                   reads the caller's teammate from the brief of the worker
#                   on the caller's pane, not from HORCH_ROLE, and refuses a
#                   name that matches no glob, `--resume`, and a
#                   HORCH_TEAMMATES_DIR other than the caller's brief's. The
#                   spawned worker's brief names the caller's role as its
#                   controller, so `horch tell` from a report pane reaches
#                   only that role. For a controller that keeps
#                   horch_access: full (see skill-importer.md).
#   `horch teammates --check` fails an empty pattern, a path separator and
#   a pattern that matches no teammate.
spawn_only: []

# mcp_servers -> --mcp-config '{"mcpServers": {...}}' --strict-mcp-config
#   Omit the key = leave the operator's MCP configuration alone.
#   {} (empty)   = exactly zero MCP servers. `--strict-mcp-config` is what
#                  makes this subtractive rather than additive.
#   {...}        = only these.
#
# NO SECRETS. These files are committed. A server that needs an API key goes in
# mcp_config_files, pointing at a file the operator owns and gitignores.
#
# A file outside ~/.config/horch/teammates can name only the servers of a
# built-in teammate, with the same value, and no mcp_config_files.
mcp_servers:
mcp_config_files: []

# ─── escape hatches ──────────────────────────────────────────────────────────
# Everything the named fields above do not cover, so a new agent-CLI flag is
# not a schema change. Appended verbatim, after the derived args.
# A file outside ~/.config/horch/teammates sets args, env, settings,
# plugin_dirs, inherit_plugins and operator_skills only to an empty value or
# to the value of a built-in teammate with the same agent.
#   claude e.g. ["--permission-mode", "acceptEdits"]
#   codex  e.g. ["-s", "workspace-write"] or ["-p", "some-codex-profile"]
#          (-p <name> layers $CODEX_HOME/<name>.config.toml over config.toml;
#          Codex 0.163.0 refuses -p while config.toml holds [profiles.<name>])
args: []
# env: set on the CLI's process, never through a shell. A value that starts
# with `~/` expands against the launch's home. NO SECRETS: point at a file the
# operator owns instead (see app-release-preparer.md).
# A value that is exactly `{path_of:<tool>}` becomes the path of that host
# tool (today: `blender`, found like `horch doctor` finds it). When the tool
# is not found, the variable is left out and the launch goes on.
# Harness-wide defaults: _base/harness-defaults.md.
env: {}

# ─── system prompt ───────────────────────────────────────────────────────────
# claude only. Names a file in system_prompt/ (the stem, no .md). The launch
# appends that file to Claude's own system prompt with
# --append-system-prompt-file, on spawn and on resume. The file is plain text,
# no frontmatter, compiled in and overlaid like _base/. A fallback on another
# harness drops it. `horch teammates --check` fails an unknown name.
#   system_prompt: sr_eng_system_prompt
system_prompt:

# ─── first instruction ───────────────────────────────────────────────────────
# Optional. Rendered as the very last line the teammate reads, after the task.
# Use it for a mandatory first move. Placeholders: {role} {task} {model}
# {session} {project_dir} {record_id} {plan_file}
# Does this teammate's provider train on what it is sent? True for the free
# tiers, where the prompts are the payment. It appends the shared warning block
# from `_base/fleet-worker.md` to the briefing, so the constraint reaches the
# WORKER as an instruction - `brief_description` only reaches the orchestrator.
# Leave false for anything paid, local, or self-hosted.
trains_on_input: false

first_instruction:
---

Everything below the frontmatter is the PERSONA: who this teammate is and what
it is for. It replaces {persona} in the base prompt.

Keep it to identity, scope, and standing constraints. Do not restate the
communication protocol - the base already carries it, and a second copy that
drifts is worse than no copy. Do not put the task here; the task arrives per
spawn.

Role-split test. Add a new teammate only when all 3 are true; otherwise
sharpen the persona of the existing teammate that is closest:
1. The work needs a different launch: another model, effort, tool set,
   permission mode or phase.
2. No existing persona can hold the new rules without contradicting the
   rules it already has.
3. The orchestrator can tell from 1 `brief_description` line when to pick
   this teammate over the closest one.

Every persona has 1 line that starts `Not responsible for:` and names the
work that this teammate hands to another teammate, by name. Example:
`Not responsible for: fixing the bugs it finds (backend-developer).`
