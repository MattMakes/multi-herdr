- `horch worktree triage` marks a folder that is not a git worktree as
  "not a worktree", shows no git facts for it and suggests `KEEP`. `horch
  worktree triage apply` refuses every other decision for it, says why, and
  changes nothing.
- A scratch worktree of a run that is still open is no longer listed as parked
  after a restart.
