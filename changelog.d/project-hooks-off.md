- The hooks of a project and of its plugins no longer run in an Antigravity
  pane. horch lists the hooks before the launch, switches off each hook that is
  not in `~/.gemini/config`, and prints 1 line for each. When horch cannot list
  the hooks, or cannot switch one off, `agy` does not start and the fallback
  teammate runs.
