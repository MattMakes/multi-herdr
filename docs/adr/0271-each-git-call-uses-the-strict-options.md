# Each git call uses the strict options

git can start a program that its configuration names: a file monitor, a
filter, a merge driver, a hook, a signing program, an ssh command, a credential
helper. horch runs git outside the sandbox of a worker, so only the operator may
choose these programs. A value of the scopes `global` and `system` is of the
operator. Each other value is of the repository. When the repository names a
program, horch puts the value of the operator over it, or the default of git, or
nothing. `GitRunner` in `crates/horch-marketplace/src/git.rs` holds the only
copy of the rule, and a program that starts git itself (`gh`) gets the same
options in its environment.

A filter changes what a commit stores, so horch never leaves one out without a
message. A call that needs a filter that only the repository sets stops and
names the filter.

The broker trusts the configuration of the repository in its own runner, because
its pane cannot write that file.

Rejected: a fixed list of `-c` options, because the repository chooses the name
of a filter. A copy of the `.git` folder with a clean `config`, because it
breaks each command that writes refs. A parser of the configuration in horch,
because it can disagree with git.

## Consequences

- ssh commands, credential helpers and signing work from the user configuration
  of the operator. The same setting in `.git/config` has no effect. To limit it
  to 1 repository, use `includeIf "gitdir:..."` in the user configuration.
- Git LFS works after `git lfs install`, also with the exact lines that
  `git lfs install --local` writes, because they name only `git-lfs` on the
  `PATH` of the operator.
- A project with another filter in its `.git/config` (git-crypt, nbstripout)
  needs the same settings in the user configuration. A filter that no file uses
  stops nothing.
- A merge driver of the repository becomes the normal text merge of git.
- horch does not push to a remote with a local path that has hooks or a filter,
  because `git push` starts these programs on this computer. The operator pushes
  by hand.
- The same rule holds in each submodule, for the commands that make git run
  there.
- Each call starts 1 to 3 more git processes. The median of `git status` in a
  clone of this repository went from 100 ms to 124 ms.
- A setting name that is not UTF-8 stops the call. git 2.26 is the oldest
  version that works.
