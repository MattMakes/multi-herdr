# Git children select their repository only by the -C directory

Every git child that horch or its tests start removes the
repository-selecting environment variables, so the `-C` directory alone
selects the repository and its config. `REPO_ENV` in
`crates/horch-marketplace/src/git.rs` lists them, and `scrub_repo_env`
removes them. A caller inside a git hook, or under `git rebase --exec`, has
`GIT_DIR` set. On 2026-10-03 a gate run under `git rebase -x` inherited
`GIT_DIR`, and test fixtures that `git init` and commit wrote into the real
repository (`core.bare=true`, `HEAD=main`, 2 commits).

Git also never answers for the parent of a worktree. A worktree of horch is
below the `.worktrees` folder of its repository, so when its `.git` file is
gone, git finds the main checkout and acts on it. Tests showed that a failed
land then reset the main checkout and overwrote an open file. So
`GitRunner::output` refuses a folder below `.worktrees` that has no `.git`
entry, and `GIT_CEILING_DIRECTORIES` covers a file that goes away after the
check. A check at each caller was rejected: a new caller can forget it.

## Consequences

- The guard does not cover a worktree outside the project, or a folder inside
  another worktree. Worktree triage closes this gap: the top folder that git
  reports must be the folder itself, else `apply` takes only `KEEP`.
- The hardened git of the broker does not use this guard. It compares the
  `.git` file with the admin folder before each command.
- A cleanup that the guard refuses is a failed cleanup with that reason
  ([ADR 0089](0089-ledger-git-calls-never-force.md)).
- `REPO_ENV` holds every name that `git rev-parse --local-env-vars` prints,
  plus `GIT_NAMESPACE` and `GIT_CEILING_DIRECTORIES`. A test checks the
  list against the host git.
- `scrub_repo_env` also removes the numbered `GIT_CONFIG_KEY_<n>` and
  `GIT_CONFIG_VALUE_<n>`.
- `scrub_repo_env` removes both the variables this process inherited and
  those set on the command. It must be called after any `Command::env`
  call, or a later call can reintroduce `GIT_DIR` and the others.
- `GitRunner::output` passes the directory again as an absolute `-C` path,
  so the repository never depends on how git searches upward from its
  working directory.
- Test fixtures that run git, such as those in
  `crates/horch-marketplace/tests/marketplace.rs`, call `scrub_repo_env`
  too. A `GIT_DIR` from a hook or `git rebase -x` would aim fixture commits
  at the real repository.
