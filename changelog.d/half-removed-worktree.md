- horch never acts on the main checkout when a worktree lost its `.git` file.
  Before, a triage ARCHIVE could commit your open files, and a land could reset
  or rebase the main checkout. The command now stops, and names the folder and
  the next step.
- `horch ledger worktree drop` restores the folder when git removes only a part
  of it, so the next drop works.
