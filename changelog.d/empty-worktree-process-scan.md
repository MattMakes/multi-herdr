- `horch ledger cancel` on macOS no longer keeps an empty worktree because
  another program started `ps` during its check for live processes.
- On Linux, `horch ledger cancel` keeps the worktree when it cannot read the
  working folder of a process of the same user. Before, it ignored that process.
