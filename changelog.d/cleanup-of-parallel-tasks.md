- The cleanup step of `horch ledger finish` deletes a landed task branch at the
  first try when several tasks finish together. It no longer writes to
  `.git/config`, and it keeps a branch with a commit that is not on the run
  branch.
- A second `horch ledger finish` after a failed cleanup runs only the cleanup.
- `horch ledger worktree drop` reports a branch that it cannot delete.
