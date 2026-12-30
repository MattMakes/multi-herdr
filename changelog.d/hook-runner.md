- `horch hook list` prints the 4 built-in hooks. With `--teammate <name>` it
  prints the merged hooks of a teammate, the level of each one, and those that
  are off or not supported. With `--runs` it counts the past runs.
- `horch hook off <id|all> [--task T-<n>]` turns a hook off, also in the panes
  that run now, and `horch hook on` turns it on again. The file is
  `~/.config/horch/hooks.yaml`. A worker cannot use the 2 commands.
