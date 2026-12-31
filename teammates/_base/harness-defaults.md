---
name: harness-defaults
description: >
  Launch defaults per harness: env, args and settings that every teammate of
  a harness gets. The operator's own config for the same key wins, unless
  the entry has `force` with the reason. Then a teammate's own value wins.
  The body has the full order. teammates/README.md "Harness defaults".
defaults:
  - harness: claude
    env:
      CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION: "false"
      DISABLE_AUTOUPDATER: "1"
  - harness: claude
    settings: {"includeCoAuthoredBy": false, "attribution": {"commit": "", "pr": "", "sessionUrl": false}}
    force: "operator request 2026-11-04: no commit or PR attribution in any Claude pane horch launches"
  - harness: codex
    args: ["-c", "tui.auto_recap=false"]
  - harness: codex
    base: fleet-worker
    args: ["-c", "notify=[]"]
    force: "00-decisions Q3: the operator's notify command after every worker turn is noise"
  - harness: opencode
    env:
      OPENCODE_DISABLE_EXTERNAL_SKILLS: "1"
    config: {"agent": {"title": {"disable": true}}}
  - harness: prime
    env:
      RLM_MAX_DEPTH: "1"
    agent_settings: {"autoRefine": {"enabled": false}}
---
# Harness defaults

For a maintainer who changes launch defaults. A worker does nothing with
this file: horch already applied these switches to its pane.

Goal: a fleet pane makes no model call that nobody reads, no CLI changes
itself during a fleet, and no personal setting of the operator reaches
worker output or a provider. The front matter is what horch applies. The
table only explains it. Change both together.

Words:
- harness: the agent CLI that a teammate runs on (claude, codex, opencode,
  prime).
- teammate: 1 file in `teammates/`. operator: the human who runs the fleet.
- `base`: the base briefing that a teammate names (for example
  `fleet-worker`). An entry with `base` goes only to those teammates.
- Each harness takes its values in its own form: `env` (environment),
  `args` (Codex), `settings` (Claude), `config` (OpenCode, sent in
  `OPENCODE_CONFIG_CONTENT`), `agent_settings` (Prime).

The roster gives each teammate the entries whose `base` matches its own (no
`base`: every teammate). At launch, horch uses only the entries of the
harness the teammate runs on. For each key, the highest rank that sets a
value wins:

1. The operator's own config. An entry with `force` skips this rank: it
   beats the operator's value, and nothing else.
2. The teammate's own value (`env:`, `args:`, `settings:`, its own
   `OPENCODE_CONFIG_CONTENT` keys). For `settings`, a teammate key replaces
   a default only on the same key path, and a teammate settings file (not
   inline JSON) replaces the whole overlay.
3. horch's fixed switches (plugins, skills, Remote Control, sandbox).
4. The entries of this file. When 2 entries set the same key, the one lower
   in the file wins.

For `env`, rank 1 depends on the harness. Claude: a value in the operator's
settings `env` beats the process env, so nothing else is needed. Other
harnesses: the default yields to the same variable in the operator's
environment only when its name is in `DEFAULT_ENV_YIELD`
(`crates/horch-core/src/runtime/context.rs`).

Each row states the goal first. The switch is the means on the CLI version
in the row. The switches were checked on the installed CLI on 2026-10-06.
The attribution row follows an operator request of 2026-11-04 and has no
check date.

| harness | default | what it stops |
|---|---|---|
| claude | `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION: "false"` | a fork of the full conversation after each turn, to suggest the next prompt (2.1.292) |
| claude | `DISABLE_AUTOUPDATER: "1"` | a pane that updates its own CLI mid-fleet. `horch fleet` updates every agent CLI before the first pane starts (`horch update`); an updater left running, or a later fleet start, can still replace a CLI |
| claude | `includeCoAuthoredBy: false` and `attribution: {"commit": "", "pr": "", "sessionUrl": false}` (`settings`, `force`) | attribution text in a commit or a PR from a pane: the `Co-Authored-By` trailer, the PR text and the session link (operator request 2026-11-04). See the note below |
| codex | `-c tui.auto_recap=false` | a hidden recap thread on the pane's model when the pane loses focus (0.160.0). It yields to `tui.auto_recap` in the operator's `config.toml` |
| codex, fleet workers | `-c notify=[]` | the operator's `notify` command after every worker turn. `force`: it applies even when `config.toml` sets `notify`. Orchestrators keep the operator's command |
| opencode | `{"agent":{"title":{"disable":true}}}` in `OPENCODE_CONFIG_CONTENT` | a title call that sends the briefing to the operator's paid `small_model` (1.18.34) |
| opencode | `OPENCODE_DISABLE_EXTERNAL_SKILLS: "1"` | the operator's personal skills from `~/.claude/` and `~/.agents/` going to a provider that trains on input. The skills that horch gives the pane still load |
| prime | `RLM_MAX_DEPTH: "1"` | recursive child sessions, each a fresh Opus context (default depth 2); the fleet orchestrator already delegates. A global `rlmMaxDepth` setting wins |
| prime | `autoRefine.enabled: false` (`agent_settings`) | Prime auto-refine. It has no env var or flag; horch builds an agent dir for each Prime launch and sets it there |

Attribution note. Both keys are set because of 2 version facts of Claude
Code: `includeCoAuthoredBy` is deprecated since 2.0.62, and the CLI ignores
it once `attribution.commit` or `attribution.pr` is set. The object form is
used because `attribution: false` needs 2.1.281, and an older CLI then skips
the whole settings file. Check both against the settings documentation of
the installed CLI before you change the entry.

Ids in a reason (`00-decisions Q3` in a `force` line) name a plan document
that is not in this repository. Read the words after the id.

## Change a default

1. Add or edit the entry in the front matter. A default for a harness other
   than claude that sets `env`: add the variable name to
   `DEFAULT_ENV_YIELD`.
2. Add or edit the table row: what the switch stops, and the CLI version it
   was checked on.
3. Use `force` only for a decision of the operator. Its text is the reason.
4. Run `horch teammates --check`. A teammate line that only repeats a
   default fails it.
5. Start 1 pane of that harness. Confirm that the behavior in "what it
   stops" is gone. If you cannot observe it, say "not verified" in the row.

To turn a switch back on for 1 teammate, set the opposite value in its file
(`CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION: "true"`, `-c tui.auto_recap=true`).
To remove or change a default for every teammate, edit this file or overlay
it in `~/.config/horch/teammates/_base/harness-defaults.md`.

When a harness CLI updates, check each of its rows against the goal of the
row. If the switch is gone, find the new one, or record in the row that the
behavior cannot be turned off.
