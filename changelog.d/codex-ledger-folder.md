- A command in the sandbox of a Codex pane can no longer write the task ledger.
  A plain `horch` command of the briefing works as before. A `horch` command in
  a script that needs the ledger stops, and its message gives the plain command
  to run.
- horch refuses a session id and a model that start with `-`.
- horch never writes a log of a check, a gate, a land or a sweep through a link.
