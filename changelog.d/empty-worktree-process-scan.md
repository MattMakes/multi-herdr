- `horch ledger cancel` on macOS no longer keeps an empty worktree because
  another program started `ps` during its check for live processes.
- `horch ledger cancel` keeps the worktree when it cannot read the working folder
  of a process of the same user. It ignores such a process only when the process
  started at least 60 s before the worktree was made. Linux hides the working
  folder of some processes that start with the login.
