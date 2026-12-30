- `horch ledger cancel` removes the worktree and the branch of the task when the
  worker made nothing in it, so the run settles without a decision from you. It
  keeps a worktree with a commit, a file or a live process, and prints why.
- `horch ledger worktree drop` works for the orchestrator of the run. For the
  worktree of a cancelled task, it names the command that removes it.
