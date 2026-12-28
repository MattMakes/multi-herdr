# Each git call uses the strict options

git can start a program that its configuration names: a file monitor, a
filter, a merge driver, a hook, a signing program, an ssh command, a credential
helper. horch runs git outside the sandbox of a worker, so only the operator
may choose these programs. `GitRunner` in `crates/horch-marketplace/src/git.rs`
holds the only copy of the rule, because each git call of horch passes through
it. `vcs::network` adds its time limit to the command that `GitRunner::strict`
builds.

- `FIXED_CONFIG` goes on every command line: no hooks folder, no file monitor,
  no maintenance, no `ext` transport, no step into a submodule.
- Before each command, git lists the configuration with the scope of each
  value. A value of the scopes `global` and `system` is of the operator. Each
  other value is of the repository, and that includes the files that it
  includes and the config of a worktree. When the repository names a program,
  horch puts the value of the operator over it, or the default of git, or
  nothing. `program_key` holds the list of these settings.
- `diff`, `log` and `show` get `--no-ext-diff --no-textconv`. `fetch` and `push`
  get `--no-recurse-submodules`.
- `status`, `diff`, `add` and `commit` make git run in each submodule. The same
  rule then holds for the configuration of each submodule.
- A filter changes what a commit stores, so horch never leaves one out without a
  message. When files use a filter that only the repository sets, the call
  stops and names the filter. Before a command that writes files, horch looks
  for such files first. For each other command, `filter.<name>.required=true`
  makes git stop where it needs the filter.
- A program that starts git itself (`gh`) gets the same options in its
  environment, through `vcs::network::bounded`.

The broker keeps its own runner (`Hardened` in
`crates/horch-core/src/taskledger/git.rs`). It trusts the configuration of the
repository, because its pane cannot write that file.

Other options: a fixed list of `-c` options cannot name a filter, because the
repository chooses the name. A copy of the `.git` folder with a clean `config`
file breaks each command that writes refs. To read the configuration in horch
and not with git means a second parser that can disagree with git.

## Consequences

- ssh commands, credential helpers and signing of the operator work from the
  user configuration (`~/.gitconfig`). The same setting in `.git/config` has no
  effect on a git call of horch. To limit it to 1 repository, use
  `includeIf "gitdir:..."` in the user configuration.
- Git LFS works after `git lfs install`. The exact lines that
  `git lfs install --local` writes are also accepted (`GIT_LFS_LINES`), because
  they name only `git-lfs` on the `PATH` of the operator.
- A project with another filter in its `.git/config` (git-crypt, nbstripout)
  needs the same `filter.<name>` settings in the user configuration. horch then
  uses them. A filter that no file uses stops nothing.
- A merge driver of the repository becomes the normal text merge of git.
- horch does not push to a remote with a local path that has hooks or sets a
  filter. The message names the remote and the hook or the filter, and the
  operator pushes by hand. `git push` starts such programs on this computer.
- A setting name that is not UTF-8 stops the call, because horch cannot put a
  value over it.
- Each call starts 1 more git, and `status`, `diff`, `add` and `commit` start 2
  more. In a new clone of this repository the median of `git status` went from
  100 ms to 124 ms. In a checkout whose `.git/config` had 4.3 MB it went from
  213 ms to 395 ms, because each git reads that file.
- `git config --show-scope` needs git 2.26.
- A test that puts a stand-in program into `.git/config` sees that it does not
  run. Put it into the file that `GIT_CONFIG_GLOBAL` names.
