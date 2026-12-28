# Worktree-claim landing is serialized under the claim registry lock

`Landing` in `crates/horch-core/src/vcs/landing.rs` handles worker worktree
claims and loss-resistant landing. It keeps 1 durable registry per
repository. Landing is serialized with that registry's lock, so concurrent
workers always rebase and fast-forward the base branch in a linear order
and no commit is lost.

## Consequences

- Once the base has moved, a failed cleanup (set upstream, remove worktree,
  delete branch) is reported as a note, not as an error. An error here once
  told the worker that the land had failed.
- `git branch -d` checks merged-ness against the upstream when one exists.
  So the cleanup sets the landed branch's upstream to its base when the
  repository's current checkout is unrelated to the landed base, and the
  delete is not refused.
- The scan for unregistered worktrees lists only changed worktrees under the
  repository's `.worktrees/` folder. The operator's own checkouts anywhere
  on disk are never reported, however dirty they are.
- The scan leaves out the paths that the task ledger records as worktrees.
  They are not in the claim registry, so without this every worker's
  `horch done` lists the other workers' worktrees as unregistered.
- A linked worktree that git cannot read (prunable, or its folder missing)
  is named as skipped, never dropped in silence. A deleted folder used to
  fail the whole scan, and `horch done` then reported nothing at all.
- The test that a long check keeps the lock uses no wall-clock margin. It
  ages the lock by hand and waits for the heartbeat. A loaded test run broke
  the earlier version at a 0.4 s stale age.
