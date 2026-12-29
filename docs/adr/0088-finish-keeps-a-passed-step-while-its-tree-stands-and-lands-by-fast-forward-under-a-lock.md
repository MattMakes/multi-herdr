# The finish pipeline keeps a passed step while its judged tree stands, and lands by fast-forward under a lock

`taskledger::finish` is the finish pipeline: the ordered, evidence-checked
steps that every attempt passes before `horch ledger done`.
`horch ledger finish` runs the run's steps in order and stops at the first
that does not pass. A re-run starts again from the top. A step that passed is
kept while the branch's tree is the tree it judged (`judged_rev`), and runs
again when a later fix changed it. Once `land` passed, the steps before it are
final, until a commit arrives that the run branch lacks. A step judges
commits, never a half-saved tree.

The land step rebases a task branch on the run branch, runs the check, and
fast-forwards the run branch, under 1 land lock per repository. The first
rebase and check run outside the lock, and the land goes on under it only when
the run branch did not move meanwhile. When it moved, the next try takes the
lock first, so a land runs the check at most twice. The lock is held until the
land is pushed and recorded, so no other land of the repository comes between
the fast-forward and the push.

`horch ledger finish` runs outside a Codex worker's sandbox, and the check
runs code that the worker wrote. So for a Codex worker the check command runs
in a shell inside the `codex sandbox` of its pane, writable only in the
worktree and the state dir, not with the operator's full rights. A check that
writes outside fails, and the file is never made. The same check of a Claude
worker runs unsandboxed, because its host already allows it.

## Consequences

- A land that stops after its rebase puts the branch back at its head before
  the land (`land::undo_rebase`). The tree that the steps before land judged
  stays, so the next finish starts no new review round. A task that is no
  longer this worker's keeps its branch as it is: another worker can use the
  worktree now.
- A rebase conflict aborts the rebase. When the target is an ancestor of the
  branch head already, nothing is rebased: a rebase would flatten the merge
  commits of the branch, and a fast-forward lands them as they are.
- A land lock is stale only after its holder's check timeout plus a margin
  for the rebase, the fast-forward and the push (`lock_stale_age`). A check
  can run under the lock, so a shorter age breaks the lock of a live holder.
  A check that runs under the lock refreshes the lock first.
- In the shared checkout only tracked files count as unclean. Its untracked
  files are the operator's or other workers', not the task's.
- The check runs in its own process group, so a terminal's signal does not
  reach it. SIGINT, SIGTERM and SIGHUP to horch kill the check's group too,
  and `CheckGroup` kills it on drop. Without this the check ran on with no
  deadline. A sandboxed check has the same timeout, and neither its processes
  nor the `codex sandbox` parent outlive it.
- `/tmp` is read-only inside the Codex sandbox, so the inner shell gets the
  pane's TMPDIR. Only the shell gets it: `codex sandbox` reads its own
  `TMPDIR` for the profile's read-only tmpdir entry, so a pane TMPDIR on
  `codex` makes that dir read-only for the check.
- Reviewers write into `<project>/.horch/reviews`, which ignores itself in
  git. A Codex sandbox may write its working tree, not the ledger's evidence
  folder.
- The code-sweep reviewer is of the other vendor: a Codex reviewer for
  Claude-built work, a Claude reviewer for Codex-built work.
- A round whose every reviewer reported stands: its findings cannot be rolled
  again. `finish --rereview` makes the next code-sweep a new round, also for
  the same tree, only when a review of the current round was cancelled or
  ended without its findings file.
- A new round cancels the old round and queues every new review task in 1
  transaction. The state file is written after it commits, so it never names
  a task that a failed commit dropped.
- The light verify profile has no code-sweep, and so no recheck step. What
  commits between check and land is a fix or the `comment-sweep` step, and
  each moves the tree, which runs check again from the top.
- A task branch is named `<run-branch>-T<seq>-<slug>`, beside the run branch,
  not under it: git cannot hold both `fleet/x` and `fleet/x/T1-y`.
- A detached finish process waits until the run file names its own PID, so it
  never ends before its starter recorded it.
