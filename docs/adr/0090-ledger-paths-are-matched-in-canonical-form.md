# Ledger paths are stored and matched in canonical form

The same folder can be spelled more than 1 way: on macOS `/tmp` is
`/private/tmp` and `/var` is `/private/var`, while git, Seatbelt and the OS
report the real, resolved paths. So horch canonicalises a path before it
compares it with git's worktree paths. `runs::root_key` is the 1 spelling
that a project root is stored and matched by: canonical when the folder
exists, else as given. Otherwise 2 spellings would make 2 projects.

## Consequences

- The import of old records compares canonical worktree paths
  (`import::known_worktrees`), because git can report a worktree through a
  different spelling than its claim recorded. Comparing raw strings would
  report live worktrees as orphans.
- A pane started with a symlinked `--cwd` runs from the canonicalised cwd,
  which can differ from the given path.
- The tests and the e2e fakes canonicalise paths the same way, because the
  macOS temp folder is a symlink and Seatbelt matches resolved paths.
