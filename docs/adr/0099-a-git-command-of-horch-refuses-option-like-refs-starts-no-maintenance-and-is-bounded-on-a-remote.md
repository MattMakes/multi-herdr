# A git command of horch refuses option-like refs, starts no maintenance and is bounded on a remote

horch runs git through 1 shared runner (`GitRunner` in
`crates/horch-marketplace/src/git.rs`). It removes the API key and the
`GIT_*` variables that locate a repository from the child, and turns hooks
off. `GitClient` in `crates/horch-core/src/vcs/git.rs` is the typed seam over
it, so a test can put a fake behind it. Every argument that names a ref or a
revision is refused when it is empty or starts with `-`, so a label or a
branch name can never become a git option.

Each command of the runner also gets `-c maintenance.auto=false` and
`-c gc.auto=0`, for that command only and never written to a repository.
`git commit`, `git merge`, `git rebase` and `git fetch` start
`git maintenance run --auto --detach`, which can go on after the command
ends. One of its tasks is `git worktree prune`. `git worktree add` first
makes `.git/worktrees/<name>` and then writes the file `locked` into it. A
prune between these 2 steps deletes the half-made entry whatever its age, and
the add fails with `could not open '.git/worktrees/<name>/locked' for
writing`. A lock of horch cannot close this, because the detached process
holds no lock of horch and outlives the command that started it.

A git command that talks to a remote (`fetch`, `ls-remote`, `push`, `pull`)
runs through `output` in `crates/horch-core/src/vcs/network.rs`. A stalled
connection must not hang a finish step: on 2026-11-08, 2 finish runs hung
for more than 1 h 50 min in a `fetch` and an `ls-remote` over ssh. `output`
gives the child ssh and http stall limits and kills the child's process
group when a wall-clock bound passes. It never retries.

## Consequences

- The 2 maintenance settings cover different versions of git.
  `maintenance.auto=false` stops the `worktree-prune` task of git 2.55 and
  the prune inside `git gc --auto` of git 2.50. git before 2.29 starts
  `git gc --auto` directly and does not read `maintenance.auto`: git 2.26.2
  still pruned with it, and `gc.auto=0` stopped it.
- A land or a rebase of horch does not repack the repository. The commits of
  the operator and of the workers still start the maintenance, and can still
  prune an entry that horch is adding. horch does not control them, and the
  time between the 2 steps is very short. A second try of
  `horch worktree new` or `horch ledger worktree new` can meet the branch
  that the failed add made.
- A test that commits and then adds a worktree with its own git commands
  needs the same 2 settings.
- The hardened runner of the broker
  (`crates/horch-core/src/taskledger/git.rs`) keeps its own
  `maintenance.auto=false`. It relies on `GIT_CONFIG_GLOBAL`, which git reads
  from version 2.32, so it does not need `gc.auto=0`.
- The stall limits go in as `-c` config, not as environment variables,
  because core code never reads the process environment (`arc_05`).
- Git ranks the operator's `GIT_SSH_COMMAND`, `GIT_HTTP_LOW_SPEED_LIMIT` and
  `GIT_HTTP_LOW_SPEED_TIME` above `-c`, so those still win. A key that the
  operator's git config sets (for example `core.sshCommand`) is not passed.
  The comparison is in lower case, because `git config --get-regexp` prints
  key names in lower case.
- A remote git command starts in its own process group, so a kill also ends
  the ssh child that holds the output pipes. Otherwise the read stays
  blocked.
