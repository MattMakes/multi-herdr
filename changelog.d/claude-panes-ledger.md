- A sandboxed Claude pane with `horch_access: full` (`app-recreator`,
  `app-release-preparer`, `skill-importer`) can no longer write the task ledger
  or the state root of horch, and it reaches no socket of the pane host. The
  `horch` commands of its briefing work as before: the unsandboxed parent of the
  pane runs them.
- In such a pane `horch ledger finish` runs the check in `codex sandbox`, with
  the rights of the pane. The host needs the `codex` program for it, and no
  Codex login. Without `codex` the finish stops and gives the reason.
- In such a pane `horch ledger finish` refuses `--wait` and `--json`. The result
  comes as a message.
- In such a pane `horch spawn` works only for a teammate with a `spawn_only`
  list, and the pane cannot run `hc`, `herdr-app` or `herdr`.
- On hc, `horch doctor` no longer prints that a sandboxed agent can reach the
  herdr-core socket: no sandbox of a Claude, Codex or agy pane opens it. An
  agent without a sandbox still reaches it.
