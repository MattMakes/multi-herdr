# Horch removes the empty worktree of a cancelled task

`horch spawn` makes the worktree of a task before the worker starts. When the
task is cancelled before the worker makes anything, that folder stayed as
`abandoned`, and it held the run open until the operator decided about it. The
operator had nothing to decide. So `horch ledger cancel` removes the worktree
and its branch after it stopped the worker, but only when each of these facts
is proved:

- The ledger recorded the worktree for this task, and the task is still
  cancelled.
- `git status` with untracked and ignored files lists nothing, and no file is
  hidden from it with `assume-unchanged` or `skip-worktree`. A copy in
  `.claude/rules/horch/` does not count when its bytes equal the rule that horch
  copied.
- The branch and `HEAD` are at the start commit, `HEAD` was never on another
  commit, and the branch has no stash.
- Each recorded process of each worker of the task is gone, and no process has
  its working folder in the worktree.

`horch` checks them, takes the lock of the worktree, and checks them all again
directly before the removal. A fact that cannot be read counts as not proved.
The worktree then stays, `cancel` prints the reason, and the operator decides
with `horch worktree triage`. No option skips a check.

The removal writes no intent, which
[ADR 0264](0264-git-runs-outside-the-write-transaction-of-the-ledger.md) asks of
the other worktree commands. An intent opens the row again when its command
dies, and the row of a cancelled task must not become open again. When this
command dies halfway, the row stays `abandoned`, and the operator decides about
what is left of the folder.

## Consequences

- A run with such a task settles without the operator. The `cleaned` event says
  what was removed and why it was safe.
- `horch ledger worktree drop` still refuses the worktree of a cancelled task.
  It names `horch worktree triage apply`, which is the command that works.
- A worktree stays when the ledger has no PID of a worker of the task, when the
  worker ran on another host, and on a system other than macOS and Linux,
  because horch cannot list the working folders of the processes there.
- A process of the same user whose working folder horch may not read keeps the
  worktree. A process of another user with such a folder is not found. A
  process counts as one of another user when it changed its user during the
  scan (`/bin/ps` runs as root), and on Linux when root owns its folder in
  `/proc`, as for a process that forbids a memory dump.
- `horch ledger run close --abandon` and a gate that is answered `no` also
  cancel tasks. They remove no worktree.
