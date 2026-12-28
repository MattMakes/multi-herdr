- Codex panes no longer start with `--dangerously-bypass-hook-trust`. horch
  lists the hooks before each launch. A user hook that you approved in Codex
  still runs. A hook of a project or a plugin that you did not approve is
  skipped with no prompt, and the pane prints 1 line for each file.
- Your plugin hooks stop in Codex panes until you review them in Codex. On the
  machine where this was measured, that is 9 plugin hooks. To approve them,
  start `codex` in the folder and review them.
- When horch cannot list the hooks in 30 s, the Codex pane starts with all hooks
  off and prints the cause.
- `horch teammates --check` refuses `--dangerously-bypass-hook-trust`,
  `hooks.state` and `features.hooks` in the `args` of a Codex teammate.
