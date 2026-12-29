# Claude panes get 1 settings overlay that sheds the operator's ambient state

Every Claude Code pane gets 1 inline JSON object through `--settings`, laid
over the operator's settings (`push_settings_arg` in
`crates/horch-core/src/harness/claude.rs`). claude's `--settings` is not
repeatable, so everything horch overlays goes into that 1 object: plugins,
skill switches, status line, sandbox, horch paths and the compaction
window. Claude Code merges settings per key, so the overlay switches off
the operator's plugins and skills for that session and touches nothing
else, in the session or on disk. A worker starts from what its teammate
file names, not from what the operator has switched on. Restricting the
setting sources instead (`--setting-sources ""`) would shed everything at
once, the operator's token-economy settings and the status line included.

A teammate gets its skills from a bundle that horch materializes for the
launch and loads as a plugin, with a short routing instruction in the
briefing. The orchestrator sheds plugins and MCP servers and keeps its
skills: `--disable-slash-commands` also removes the built-in `/context` and
`/config`, and there is no way to keep just those 2.

`plugin_skills: { <plugin>: [a, b] }` lets a teammate use 2 skills of a
plugin that ships many (`crates/horch-core/src/harness/claude_plugins.rs`).
horch loads a filtered copy of the plugin from the launch's bundle, minus
every skill and command the teammate did not name, switches the installed
original off and the copy on, and names the skills in the briefing. A copy
is needed because Claude Code ignores `skillOverrides` for a plugin skill
(tested live, Claude Code 2.1.283 and 2.1.289), so only a copy without the
other skills hides them.

## Consequences

- The operator's globally enabled plugins go off by name unless the
  teammate inherits plugins. The operator's own `skillOverrides` are not
  restated: they still apply, because settings merge per key.
- The skills synced from claude.ai go off unless the teammate opts back
  in, whatever `inherit_plugins` says. `syncClaudeAiSkills: false` given
  through `--settings` hides them for this session only. The same value in
  the operator's `settings.json` would trash the on-disk cache.
- Because a plugin skill ignores `skillOverrides`, a disabled
  `<plugin>:<skill>` switches its whole plugin off.
- The ambient copies of skill-creator go off in every pane, the official
  plugin as a plugin: the orchestrator carries its own as
  `horch:skill-creator` and no worker has one.
- `remoteControlAtStartup` is stated in every pane: `true` only for an
  orchestrator that sets `remote_control`, `false` everywhere else. An
  operator or organization default of "on" must never reach a worker, and
  `Roster::check` refuses `remote_control` on a worker.
- The operator's `statusLine` block is copied into the overlay, so every
  pane keeps it. A pane with no status line shows no model, no context
  usage and no session cost, and a fleet is where that matters most.
- A filtered plugin copy keeps the plugin's agents, hooks, MCP and LSP
  servers and scripts: `plugin_skills` narrows skills, not tools. Commands
  go with the skills, because Claude Code lists a command as a skill, and
  the manifest keys that would bring other skills back are dropped.
- Each named plugin skill's copy must hold the bytes that the bundle's
  plan pinned for it, or the launch fails. A launch with no skills bundle
  has nowhere to put a copy and is refused: the original plugin would load
  with every skill.
- The launcher holds the bundle until the agent exits. Agents read skill
  files lazily, and dropping the bundle removes its directory.
- A bundle directory is named after the ledger record id only when the id
  is 1 plain path component that no bundle uses yet. A legacy record id
  can hold `/` or `..`, which must never name a directory.
- horch reads the operator's settings chain (managed, user and project
  files) to find the auto-compact window. The project files belong to the
  repository, which is not trusted, so each read is bounded: a FIFO, a
  device or a file over 1 MiB counts as absent, and a hostile repository
  cannot block or bloat a launch.
