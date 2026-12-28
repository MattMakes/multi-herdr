- Each git call of horch takes the programs that git can start only from your
  user configuration (`~/.gitconfig`): ssh command, credential helpers, filters,
  merge drivers, signing. The same settings in the `.git/config` of a project
  have no effect on horch. Git LFS works in both places. To set such a program
  for 1 project, use `includeIf "gitdir:<folder>/"` in `~/.gitconfig`.
- horch does not push to a remote with a local path that has git hooks. It says
  so, and you push that branch by hand.
