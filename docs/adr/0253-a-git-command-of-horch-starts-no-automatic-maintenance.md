# A git command of horch starts no automatic maintenance

Each git command of the shared runner gets `-c maintenance.auto=false` and
`-c gc.auto=0` (`FIXED_CONFIG` in `crates/horch-marketplace/src/git.rs`).
horch sets them for 1 command and never writes them to the configuration of a
repository.

`git commit`, `git merge`, `git rebase` and `git fetch` start
`git maintenance run --auto --detach`, which can go on after the command ends.
One of its tasks is `git worktree prune`. `git worktree add` first makes
`.git/worktrees/<name>` and then writes the file `locked` into it. A prune
between these 2 steps sees an entry with no `gitdir` file, deletes it whatever
its age, and the add fails with
`could not open '.git/worktrees/<name>/locked' for writing`. A lock of horch
cannot close this, because the detached process holds no lock of horch and
outlives the command that started it.

## Consequences

- The 2 settings cover different versions of git. git 2.55 has a
  `worktree-prune` task that runs when 1 entry looks stale, so a half-made
  entry starts the prune itself. git 2.50 prunes as a part of `git gc --auto`,
  which runs only above the limit of loose objects. `maintenance.auto=false`
  stops both. git before 2.29 starts `git gc --auto` directly and does not
  read `maintenance.auto`: git 2.26.2 still pruned with it, and `gc.auto=0`
  stopped it.
- A land or a rebase of horch does not repack the repository. The commits of
  the user and of the workers still start the maintenance.
- Those commits can still prune an entry that horch is adding. horch does not
  control them, and the time between the 2 steps is very short. A second try
  of `horch worktree new` or `horch ledger worktree new` can meet the branch
  that the failed add made.
- A test that commits and then adds a worktree with its own git commands needs
  the same 2 settings.
- The hardened runner of the broker keeps its own `maintenance.auto=false`
  (`REPOSITORY_CONFIG` in `crates/horch-core/src/taskledger/git.rs`). It relies
  on `GIT_CONFIG_GLOBAL`, which git reads from version 2.32, so it does not
  need `gc.auto=0`.
