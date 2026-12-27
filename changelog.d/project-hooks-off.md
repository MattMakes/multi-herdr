- The hooks of a project no longer run in a Claude pane. When a
  `.claude/settings.json` or `.claude/settings.local.json` of the workdir or
  of the main checkout sets `hooks`, `disableAllHooks` or `enabledPlugins`, or
  is not a JSON object, the pane loads only the user settings. The project
  skills are then off too. The pane prints 1 line with the file and the reason.
- The hooks of a project and of its plugins no longer run in an Antigravity
  pane. horch lists the hooks before the launch, switches off each hook that is
  not in `~/.gemini/config`, and prints 1 line for each. When horch cannot list
  the hooks, or cannot switch one off, `agy` does not start and the fallback
  teammate runs.
