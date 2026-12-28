# The ledger's git calls never force and never lose work

Every git call of the task ledger (run branch, worktrees, land, cleanup,
triage) names its directory with `-C` and never depends on the current
directory. No call ever forces: no `--force`, no `-f`, no `-D`. Keeping a
redundant branch or tree is preferred over destroying work. The 1
`git reset --hard` is the undo of a land's own rebase: it puts a task branch
back at the head that the finish steps judged
([ADR 0088](0088-finish-keeps-a-passed-step-while-its-tree-stands-and-lands-by-fast-forward-under-a-lock.md)).
Each call goes through `horch_marketplace::git::GitRunner`, the 1 git runner
of horch: it never prompts, runs in the C locale, and runs without the
caller's git repository variables, because a `GIT_DIR` set by a git hook wins
over `-C`.

Worktree triage applies the operator's decision for each parked worktree
under the same rule (`taskledger::triage::apply`). Each decision runs on its
own and records 1 event. Before a folder is removed, horch proves that no
commit and no uncommitted file is lost: `unsafe_to_remove` says so, or an
archive or trash ref, read back, holds the tip. A failed step deletes nothing
and leaves the row `cleanup_failed` with the reason. `LAND` never moves the
default branch.

A cleanup that cannot succeed stays failed, because nothing forces it. A
watchdog retries a `cleanup_failed` worktree only when 1 hour has passed since
its own last retry, and it writes a `cleanup_failed` event only when the
reason differs from the stored one. Without this a cleanup that cannot
succeed, such as a branch that another worktree uses, repeats on each pass of
each watchdog: 1 branch wrote 144,952 events in 9 days.

## Consequences

- A landed worktree's branch is deleted with `git branch -d` after its
  upstream is set to the run branch, so git itself verifies that the work is
  on the run branch. A refusal of `-d` is ignored: the redundant branch stays.
- A branch holds unique work when no other durable ref reaches its commit. A
  local branch, a tag or a remote ref is a copy. A reflog or a linked HEAD is
  not.
- The ledger records a branch, but ordinary git commands can detach or switch
  the live checkout. A tree is never removed while its HEAD differs from the
  recorded branch (`worktree_ops::verified_head`): keeping the recorded branch
  would not preserve the actual checkout's commit. The check is repeated
  directly before removal.
- `ARCHIVE` keeps its work at a local ref under `refs/horch/archive/`.
  `DELETE` keeps it at a dated ref under `refs/horch/trash/` until
  `horch ledger gc` deletes it after `TRASH_DAYS`. The time is in the ref
  name, so a folder that never had a ledger row is dated too. Only local refs
  are used, so no remote is needed.
- A new ref is created only when none exists, and an existing one moves only
  forward. `gc` deletes a trash ref with its old value as a guard: a ref that
  moved is kept.
- After `DELETE` removed the folder, the worktree's branch is deleted only
  when the trash ref, read back, holds the branch's commit.
- `LAND` and `PR` need the checked-out branch to be the recorded branch.
  `DELETE` and `ARCHIVE` also take a worktree on another branch: the ref holds
  its HEAD, and both branches stay.
- The operator's triage reply is parsed by code, never by a model. Any bad
  line refuses the whole reply, so no decision runs from a typo.
- The conflict check of triage uses `git merge-tree --write-tree`, which
  touches no ref, index or folder.
- `ledger status` runs often, so it sums the stored sizes of a run's parked
  worktrees and never walks a folder. `horch worktree triage` measures them.
- The time of the last cleanup retry is in the memory of the watchdog process.
  A column would need a new schema version, and a watchdog of an older version
  stops when the schema is newer. So a restarted watchdog tries again at once,
  and a ledger with N watchdogs gets at most N tries an hour for 1 worktree.
  1 conditional `UPDATE` compares and stores the reason, so 2 watchdogs do not
  write the same reason twice.
