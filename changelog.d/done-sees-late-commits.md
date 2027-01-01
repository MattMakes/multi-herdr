- `horch ledger done` refuses while a commit of the task has not landed. A
  commit made after a passed `horch ledger finish` stayed behind without a
  word. `done` now names the worktree and the number of commits, and says to
  run `horch ledger finish` again. Work that landed by a squash or a rebase
  does not count.
- `horch ledger finish` lands the commits that a member of a shared worktree
  makes after its group landed. It said that every step passed and landed
  nothing.
