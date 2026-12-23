- A git command that horch runs no longer starts git's automatic maintenance.
  With git 2.54 or later, that maintenance could delete the entry of a worktree
  that another command was adding, and `git worktree add` then failed with
  `could not open '.git/worktrees/<name>/locked'`.
