- A new pane always gets its whole launch command. Before, macOS cut a command
  of 1024 bytes or more when the shell of the pane started slowly, for example
  with long folder paths, and the pane waited forever. This holds for
  `horch fleet`, `horch orchestration`, `horch spawn`, the telemetry collector
  and `horch smoke`.
