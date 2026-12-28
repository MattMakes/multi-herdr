# The ledger's git calls never force and never lose work

Every git call of the task ledger (`taskledger::git`: run branch, worktrees,
land, cleanup, and `taskledger::worktree_ops`) names its directory with `-C`
and never depends on the current directory. No call ever forces: no
`--force`, no `-D`, no `reset`. Keeping a redundant branch or tree is
preferred over destroying work. Each call goes through
`horch_marketplace::git::GitRunner`, the 1 git runner of horch: it never
prompts, runs in the C locale, and runs without the caller's git repository
variables, because a `GIT_DIR` set by a git hook wins over `-C`.

## Consequences

- `worktree_ops::delete_branch` deletes a branch with
  `git update-ref -d <ref> <tip>`. The caller first proves that the work of
  that exact tip is elsewhere: `cleanup` that the run branch holds it,
  `drop_worktree` that another ref holds it. Git refuses when the branch moved
  after the proof. A branch that a worktree has checked out stays.
- `land::put_back` undoes the rebase of a red land with no `reset`.
  `git update-ref HEAD <tip> <rebased head>` refuses when a commit came in
  between. `git read-tree -m -u <rebased head> <tip>` then changes the files,
  and refuses when that would overwrite an edit. HEAD goes back to the rebased
  head then.
- `git branch -d` is not used here. It needs an upstream in `.git/config` to
  compare with the run branch, and parallel cleanups fail to write that file
  while 1 of them holds its lock.
- A branch that could not be deleted is an error, and the command can run
  again. A `branch.<name>` config section that stays is only reported.
- `drop_worktree` decides whether a branch holds unique work by excluding the
  branch itself from every durable ref. A reflog or a linked HEAD is not
  another published copy. A local branch, a tag or a remote ref is a copy.
- The ledger records a branch, but ordinary git commands can detach or switch
  the live checkout. `worktree_ops::verified_head` never lets a tree be
  removed while its HEAD differs from the recorded branch: keeping the
  recorded branch would not preserve the actual checkout's commit.
  `drop_worktree` repeats this check after the ref and commit safety checks,
  directly before removal, so a checkout changed during those reads stays
  intact.
