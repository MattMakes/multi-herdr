- `horch ledger finish` lands the new commits of a second worktree. When a task
  had landed and its worker made another worktree, `finish` said that every step
  passed and landed nothing. It now runs the check, the sweeps, the land, the
  pull request step and the cleanup again.
