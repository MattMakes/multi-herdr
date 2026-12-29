# Git never answers for the parent of a worktree

A worktree of horch is below the `.worktrees` folder of its repository. When
its `.git` file is gone, git looks in the folders above it and finds the main
checkout. Each git command on the worktree then acts on the main checkout. On
2026-12-27 a drop said "worktree is on main" for a half-removed folder. Tests
then showed that triage ARCHIVE changed the main checkout, that a failed land
reset it and overwrote an open file, and that a land rebased its branch.

`GitRunner::output` in `crates/horch-marketplace/src/git.rs` holds the only
guard, because all these calls go through it:

- For a folder below a `.worktrees` folder, git runs only when a `.git` entry
  is in that folder, or between it and `.worktrees`. Else the call fails with
  `GitError::NoGitFile`, which names the folder and the next step.
- Git also gets `GIT_CEILING_DIRECTORIES` with that `.worktrees` folder, so it
  never looks above it. This covers a `.git` file that goes away after the
  check.

A check at each caller was the other option. It needs about 20 checks, a new
caller can forget it, and the file can go away between the check and the call.

## Consequences

- A subfolder of a worktree still works, because a worker runs `horch` there.
  The folder that the ledger records is the root of the worktree, so nothing
  between it and `.worktrees` has a `.git` entry.
- This guard does not cover each folder. A worktree outside the project can
  have another repository above it, and a folder can be inside another
  worktree. Worktree triage closes this gap with its own check
  (`not_a_worktree` in `taskledger/triage/facts.rs`): the top folder that git
  reports must be the folder itself. If it is not, `apply` takes only `KEEP`
  ([ADR 0097](0097-worktree-triage-never-loses-work.md)).
- The hardened git of the broker does not use this function. It compares the
  `.git` file with the admin folder before each command.
- A drop whose `git worktree remove` stops halfway restores the missing files
  before it forgets its intent. When it cannot, the intent stays, and the drop
  is complete after somebody removes the folder ([ADR
  0264](0264-git-runs-outside-the-write-transaction-of-the-ledger.md)).
- A cleanup that this guard refuses is a failed cleanup with that reason. The
  watchdog goes on with the other worktrees ([ADR
  0250](0250-a-watchdog-retries-a-failed-worktree-cleanup-once-an-hour.md)).
