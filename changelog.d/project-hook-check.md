- The check of the project files before a Claude pane starts now covers each
  repository inside the project, and the files of a submodule that git does not
  track.
- A roster file outside `~/.config/horch/teammates` can set only `args` that
  horch ships for the same harness. horch does not load a file with other
  `args`. The warning and `horch teammates --check` name the file and the
  `args`. To keep them, move the file to `~/.config/horch/teammates`.
- horch finds an `agy` with no login also when a new version of `agy` says it in
  other words. When `agy` cannot list its hooks, the message has the first error
  line of `agy`.
