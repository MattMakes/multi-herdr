# horch-marketplace

## Purpose

Skill sources, installs and the lockfile behind `horch skills install` and `horch marketplace`. It resolves a source, fetches a pinned commit, checks its digest and writes `marketplace.lock`.

## Ownership

- `source.rs`, `resolver.rs`, `model.rs`, `manifest.rs`: sources, revisions and skill manifests
- `installer.rs`, `store.rs`, `lockfile.rs`, `integrity.rs`: the store under the data root, installs and digests
- `git.rs`: the git runner and `REPO_ENV`, the list of `GIT_*` variables removed from every git child
- `catalog.rs`: the bundled-skill catalog types
- `fsx.rs`: this crate's own file helpers
- `yaml.rs`: the 1 reader of YAML text for this crate, `horch-core` and `horch`. It holds the limits for aliases and depth, and the rules for booleans, numbers, empty values and equal keys
- `tests/support/`: helpers that the tests of `horch-core`, `horch` and `horch-e2e` include by path. `fixture-git` is the git of a test: `fixture_git` links it into the folder of the test, and it reads only the `gitconfig` beside the link. `child.rs` runs 1 test of the same binary in a child process with an environment. `tests/git_environment.rs` proves the scrub of `GitRunner` with it

## Local Contracts

- This crate must not depend on `horch-core`. `horch-core` depends on it, so this crate cannot use the `DirLock` or the `fsx` of `horch-core`
- `scripts/check-deps.sh` (`allowed_marketplace`) lists the only direct dependencies it may have
- The store changes only under the guard directory lock `marketplace.lock.guard` ([ADR 0167](../../docs/adr/0167-marketplace-store-changes-only-under-a-guard-directory-lock.md))
- A skill source, a revision, a URL and a lock entry are untrusted input. Validate each before it reaches git or the file system. A git skill is fetched with hooks off and checked out without a worktree ([ADR 0168](../../docs/adr/0168-marketplace-treats-skill-sources-and-lock-entries-as-untrusted-input.md))
- No digest covers a Python cache and no copy takes one. `integrity::is_python_cache` is the rule: a `__pycache__` folder, or a `.pyc` file beside its `.py` source. A `.pyc` file with no source is an error. `crates/horch-core/build.rs` repeats the rule, because it cannot use this crate
- A git child selects its repository only by the `-C` directory ([ADR 0162](../../docs/adr/0162-git-children-select-their-repository-only-by-the-c-directory.md))
- `GitRunner::output` refuses a folder below `.worktrees` that has no `.git` entry, and stops git from looking above `.worktrees`. Start git for a worktree only through it ([ADR 0162](../../docs/adr/0162-git-children-select-their-repository-only-by-the-c-directory.md))
- `GitRunner` takes each program that git can start only from the user configuration of git. Start git only through `GitRunner::output`, `run` or `strict`, and give a program that starts git itself the options with `give_options_to`. A new git setting that names a program needs a row in `program_key` and a test with a stand-in program ([ADR 0271](../../docs/adr/0271-each-git-call-uses-the-strict-options.md))
- `scripts/phase-gate.sh` unsets the same variables that `REPO_ENV` names. Change both together ([ADR 0183](../../docs/adr/0183-repository-scripts-pin-the-environment-that-git-and-horch-read.md))

## Work Guidance

## Verification

- `HORCH_REQUIRE_GIT=1 cargo test -p horch-marketplace`
- The CLI side: `cargo test -p horch --test all skills_cli::`
- End to end, after `cargo build --workspace --bins`: `cargo test -p horch-e2e --test all marketplace::`

## Child KEYS Index

- None
