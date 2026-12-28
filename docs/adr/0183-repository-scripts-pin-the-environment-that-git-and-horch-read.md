# Repository scripts pin the environment that git and horch read

The gate and the `justfile` do not let an inherited environment decide
which repository git writes to or which roster horch reads.
`scripts/phase-gate.sh` unsets every `GIT_*` variable that can aim a git
call at a repository. These are the names that `REPO_ENV` in
`crates/horch-marketplace/src/git.rs` removes from every git child that
horch starts, and the 2 lists change together.

A gate run under `git rebase -x` once wrote test fixture commits into the
real repository.

## Consequences

- Rebase first, then run the gate. Never run the gate or a test under
  `git rebase -x` or from a git hook.
- The `justfile` exports `HORCH_TEAMMATES_DIR` to the `teammates/` of this
  checkout for every recipe. `horch` otherwise falls back to the roster
  that is compiled in, and a fleet launched from another directory would
  silently ignore edits to `teammates/`.
