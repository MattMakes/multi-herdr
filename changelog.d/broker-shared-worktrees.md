- A sandboxed Claude worker can now work in a shared worktree of its group,
  finish its task and close the group. A worker that cannot write in the
  worktree of its group gets an isolated worktree, and the ledger records the
  reason on its task.
