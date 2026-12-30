- `horch ledger run close --abandon` says that the pull request and the remote
  branch of the run stay open, and prints the `gh pr close` command that closes
  them. When a parked worktree keeps the run open, the message says why an empty
  worktree also needs a decision.
