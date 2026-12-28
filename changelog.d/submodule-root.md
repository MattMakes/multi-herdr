- The `grill` skill copies an input file to the work tree in a submodule and in
  a checkout made with `--separate-git-dir`, and no longer into the git folder.
- `horch` takes the work tree as the project root in a submodule and in a
  checkout made with `--separate-git-dir`. `horch worktree new` makes
  `.worktrees/` there, and `horch worktree land` merges there. Before, the git
  folder was the project root: `horch` does not move a run that it recorded with
  the git folder.
- A sandboxed Claude worker in a submodule or in a checkout made with
  `--separate-git-dir` can write the git folder of that repository and its
  `.worktrees/`, so it can commit. It cannot write the git folder of the super
  project.
