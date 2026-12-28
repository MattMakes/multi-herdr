- Each git call of horch takes the programs that git can start only from your
  user configuration (`~/.gitconfig`): ssh command, credential helpers, merge
  drivers, signing. The same settings in the `.git/config` of a project have no
  effect on horch. To set such a program for 1 project, use
  `includeIf "gitdir:<folder>/"` in `~/.gitconfig`.
- When files of a project use a filter that only its `.git/config` sets (for
  example git-crypt or nbstripout), horch stops and names the filter. Copy the
  `filter.<name>` settings into `~/.gitconfig`. Git LFS works in both places.
- horch does not push to a remote with a local path that has git hooks or sets a
  filter. The message names the remote and the hook or the filter, and you push
  that branch by hand.
