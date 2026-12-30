# The ledger's git calls never force and never lose work

Every git call of the task ledger (run branch, worktrees, land, cleanup,
triage) names its directory with `-C` and never depends on the current
directory. No call ever forces: no `--force`, no `-f`, no `-D`. Keeping a
redundant branch or tree is preferred over destroying work. The undo of a
land's own rebase
([ADR 0088](0088-finish-keeps-a-passed-step-while-its-tree-stands-and-lands-by-fast-forward-under-a-lock.md))
uses no `reset`: it moves the ref only from the rebased head, and `read-tree`
refuses to overwrite an edit. Each call goes through `horch_marketplace::git::GitRunner`, the 1 git runner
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

`horch ledger cancel` removes the worktree of a cancelled task when horch proves
that nobody made anything in it: no file, no commit, no stash, and no process of
a worker or in the folder. Before this, the empty folder stayed `abandoned` and
held the run open for a decision that the operator did not have to make. A fact
that cannot be read counts as not proved, and no option skips a check. The 1
exception is a process that is older than the folder
([ADR 0291](0291-a-process-that-is-older-than-the-worktree-does-not-keep-it.md)). This
removal writes no intent
([ADR 0288](0288-git-runs-outside-the-write-transaction-of-the-ledger.md)): the
repair of an intent opens the row again, and the row of a cancelled task must
not become open.

## Consequences

- A branch is deleted with `git update-ref -d <ref> <tip>` after horch proved
  that the work of that exact tip is elsewhere, so git refuses when the branch
  moved after the proof. `git branch -d` is not used: it needs an upstream in
  `.git/config`, and parallel cleanups fail to write that file.
- Only the cancel of 1 task removes a worktree. `run close --abandon` and a gate
  that is answered `no` leave it, and so does a system where horch cannot list
  the working folders of processes. The operator then decides with
  `horch worktree triage`.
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
