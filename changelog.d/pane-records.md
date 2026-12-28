- horch checks the records about a pane before it uses them. `horch spawn` from
  a worker pane, `horch done` and a restored pane use the session record of the
  ledger and only the brief that `horch spawn` wrote. A message goes to the pane
  that the session record names. A worker that an older horch started must ask
  the orchestrator to spawn, and its `horch done` reports to the orchestrator.
- A roster file outside `~/.config/horch/teammates` can set `env`, `settings`,
  `plugin_dirs`, `inherit_plugins`, `operator_skills` and the exec rules of
  Codex only to an empty value or to a value that horch ships. `config` and
  `agent_settings` of a harness default have the same rule. A project file for
  opencode, pi or prime now needs `inherit_plugins: false`. The warning names
  the file and the field. To keep other values, move the file to
  `~/.config/horch/teammates`.
- A sandboxed Claude pane with `horch_access: full` can no longer write the
  folders of the state root that horch and the harnesses load files from. horch
  refuses to start a pane when 1 of these folders is a link.
