- `horch ledger finish` no longer waits for the land lock when a task has no
  commit of its own and its worktree only moved forward to a newer run branch.
  The steps `land` and `pr` then end with `not_applicable`.
