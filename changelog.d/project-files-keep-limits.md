- A project file no longer widens the limits of a pane. Codex does not start in
  a project with rules in `.codex/rules/`: move them out of the project. A
  Claude teammate with `sandbox:` takes only the permissions `deny` and `ask`
  from a project: put the others in your own `~/.claude/settings.json`.
- A Codex write pane no longer changes `.codex` or `.git/config` of its
  checkout. Run `git config`, `git remote add` and `git branch -m` outside the
  pane.
- `horch` writes a hook run only to a regular file, stops only a process that
  is the shared Chrome or its supervisor, and runs the tool probes of
  `horch workflow plan` outside the project.
