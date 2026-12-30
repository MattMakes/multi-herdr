# A process that is older than the worktree does not keep it

`horch ledger cancel` removes an empty worktree only when no process works in it
([ADR 0089](0089-ledger-git-calls-never-force.md)). Linux hides the working
folder of a process that is not dumpable or that has more capabilities, also
from its own user. A normal login has such processes, so horch kept every empty
worktree there. No other file that Linux lets horch read names the folder.

So horch ignores a process of the same user with a hidden working folder when it
started at least 60 s before the worktree folder was made. A process that starts
in the folder, or that a worker starts from it, is younger than the folder and
keeps it. When 1 of the 2 times is unknown, the process keeps the worktree. The
rule is the same on every platform.

## Consequences

- Accepted risk: horch does not see a hidden process that is older than the
  folder and moved into it later. The checks for files, commits and stashes and
  for the recorded processes of the workers do not change, so no work is lost.
- Accepted risk: the 2 times use the wall clock. When the clock goes back by
  more than 60 s after the folder was made, a younger process can look older.
- After a restart of the machine, the hidden processes of the new login are
  younger than an old worktree and keep it. The operator then decides with
  `horch worktree triage`.
