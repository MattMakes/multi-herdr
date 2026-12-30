- `horch ledger worktree` no longer blocks other `horch` commands while git
  runs. When a worktree command dies halfway, the next one finishes or undoes
  its work and keeps each commit and each changed file.
