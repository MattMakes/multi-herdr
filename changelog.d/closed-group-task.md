- A task that is queued again after its worktree group closed gets a new
  shared worktree such as `G-<group>-2`, also when the run has no cleanup step
  or the cleanup of the first worktree failed. Before, `horch ledger worktree
  new` failed with "UNIQUE constraint failed: worktrees.path" or said that the
  group has no open worktree.
