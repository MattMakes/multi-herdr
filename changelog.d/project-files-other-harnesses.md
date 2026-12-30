- A project folder can no longer start a command in an unattended `agy`, Codex
  or pi worker. `agy` does not start in a project that gives it an MCP server,
  and `horch spawn` uses the fallback. A Codex pane starts with each MCP server
  of the project off, and Codex does not start when the project config sets a key
  that horch does not know to be safe, such as `shell_environment_policy`. pi
  starts with `--no-approve`: it ignores `.pi/` of the project and still reads
  `AGENTS.md`. The pane or the spawn names the file and the key.
