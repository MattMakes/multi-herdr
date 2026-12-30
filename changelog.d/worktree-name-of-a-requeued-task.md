- A requeued task can use the worktree name of an earlier attempt again. When
  an earlier worktree of the ledger holds the path or the branch, horch adds a
  suffix such as `-2` and prints the new name. This also covers `--from`,
  scratch worktrees, group worktrees and `horch spawn`.
- A `horch ledger worktree new` that cannot write its ledger row now removes
  the worktree and the branch that it made.
