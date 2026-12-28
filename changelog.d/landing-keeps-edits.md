- A red landing keeps the edits and the commits that a worker made while the
  check ran. The branch then stays on its rebase, and the step note says so.
- A landing stops when the worktree changed while its check ran. A commit that
  the check did not see no longer lands, and an uncommitted edit no longer lets
  a landing pass.
