- A command in the sandbox of a Codex pane can no longer write the task ledger.
  A plain `horch` command of the briefing works as before. A `horch` command in
  a script that needs the ledger stops, and its message gives the plain command
  to run.
- `horch spawn --resume` refuses a session that only an old JSON session file
  has. Run `horch ledger import` first, then resume it.
- `horch worktree list` stops with an error when it cannot read the task
  ledger. Before, it listed the worktrees of ledger tasks as unregistered.
- horch refuses a session id and a model that start with `-`.
- horch never writes a log of a check, a gate, a land, a sweep or a watchdog
  through a link.
